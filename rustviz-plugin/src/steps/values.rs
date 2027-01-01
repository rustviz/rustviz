//! Interpret only the typed, accepted source. MIR, compiler storage
//! lifetimes and the picture cannot contribute an answer here.
use super::{
    history::{Action::*, *},
    written::{
        Action as Statement, Expr, Form, FormatInput, Function, Ingredient, Place, Scope, Slot,
        Target, TargetPath,
    },
    Kind, Paths,
};
use serde::Serialize;

mod carriers;

#[derive(Debug, Serialize)]
pub(super) enum Error {
    MissingReceipt(Slot),
    MissingResult,
    Carrier,
}

type Check<T> = Result<T, Error>;

// A pending operand belongs to one parent. It is deliberately neither
// Copy nor Clone. Its ID survives later arguments changing the slot.
struct Pending {
    input: Input,
    // Some effects produce unit without carrying a value from a
    // previous event. Their row still constrains the enclosing store.
    row: Option<usize>,
}

#[derive(Clone, Copy)]
enum Destination {
    Local(Place),
    Caller,
    Operand,
}

enum Observation {
    Break { first: usize, last: usize },
    Reservation(Slot),
}

struct Cut {
    why: Observation,
    at: usize,
    active: Vec<Slot>,
    states: Vec<State>,
    fields: Vec<Vec<State>>,
}

struct Frame<'a> {
    f: &'a Function,
    slots: Vec<State>,
    fields: Vec<Vec<State>>,
    parts: Parts,
    active: Vec<Slot>,
    closes: Vec<Close>,
    events: Vec<Event>,
    forwarded: std::collections::BTreeMap<Id, Vec<Forward>>,
    cuts: Vec<Cut>,
}

impl Frame<'_> {
    fn emit(&mut self, row: usize, action: Action) -> Id {
        let id = self.events.len();
        self.events.push(Event { row, action });
        id
    }

    fn observe(&mut self, why: Observation) {
        self.cuts.push(Cut {
            why,
            at: self.events.len(),
            active: self.active.clone(),
            states: self.active.iter().map(|&slot| self.slots[slot]).collect(),
            fields: self
                .active
                .iter()
                .map(|&slot| self.fields[slot].clone())
                .collect(),
        });
    }

    fn gap(&mut self, previous: usize, next: usize) {
        if previous >= next {
            return;
        }
        let f = self.f;
        let mut first = previous + 1;
        for &row in f.in_comment.range(first..=next) {
            if first < row {
                self.observe(Observation::Break {
                    first,
                    last: row - 1,
                });
            }
            first = row + 1;
        }
        if first <= next {
            self.observe(Observation::Break { first, last: next });
        }
    }

    fn owner(&self, slot: Slot) -> Check<Id> {
        match self.slots[slot] {
            State::Full(k) | State::Partial(k) => Ok(k),
            _ => Err(Error::MissingReceipt(slot)),
        }
    }

    fn present(&self, place: Subject) -> Check<Id> {
        let state = match place.field {
            None => self.slots[place.slot],
            Some(_) if self.f.bindings[place.slot].ty.is_reference() => self.slots[place.slot],
            Some(index) => *self.fields[place.slot]
                .get(index)
                .ok_or(Error::MissingReceipt(place.slot))?,
        };
        if let State::Full(receipt) = state {
            Ok(receipt)
        } else {
            Err(Error::MissingReceipt(place.slot))
        }
    }

    fn contents(&self, slot: Slot) -> impl Iterator<Item = Portion> + '_ {
        self.fields[slot]
            .iter()
            .enumerate()
            .filter_map(|(index, &state)| {
                if let State::Full(receipt) = state {
                    Some(Portion { index, receipt })
                } else {
                    None
                }
            })
    }

    // A leaf changes its entire subtree, if any, and may change
    // completeness, never the installation of a proper ancestor.
    fn change(&mut self, slot: Slot, i: usize, new: State) -> Check<()> {
        let members = self.f.bindings[slot].owned();
        let root = self.owner(slot)?;
        let states = &mut self.fields[slot];
        states[members.subtree(Some(i))].fill(new);
        let mut up = members.parent_of(i);
        while let Some(a) = up {
            let (State::Full(k) | State::Partial(k)) = states[a] else {
                return Err(Error::MissingReceipt(slot));
            };
            let full = members
                .subtree(Some(a))
                .skip(1)
                .all(|j| matches!(states[j], State::Full(_)));
            states[a] = if full {
                State::Full(k)
            } else {
                State::Partial(k)
            };
            up = members.parent_of(a);
        }
        self.slots[slot] = if states.iter().all(|s| matches!(s, State::Full(_))) {
            State::Full(root)
        } else {
            State::Partial(root)
        };
        let kept = self.contents(slot).collect();
        self.parts.remaining.insert(self.events.len() - 1, kept);
        Ok(())
    }

    fn read(&mut self, source: Place, field: Option<&Selection>, mode: Mode) -> Check<Pending> {
        let place = source.subject(field);
        let slot = source.slot;
        let receipt = self.present(place)?;
        let row = source.token.first;
        let moved = mode == Mode::Move;
        let id = self.emit(
            row,
            Read {
                source,
                field: field.cloned(),
                receipt,
                mode,
            },
        );
        if moved {
            let hole = State::Moved(id);
            if let Some(index) = place.field {
                self.change(slot, index, hole)?;
            } else {
                self.slots[slot] = hole;
                self.fields[slot].fill(hole);
            }
        }
        Ok(Pending {
            input: Input::From(id),
            row: Some(row),
        })
    }

    fn destroy(&mut self, slot: Slot, row: usize, cause: Cause) {
        let b = &self.f.bindings[slot];
        let (State::Full(value) | State::Partial(value)) = self.slots[slot] else {
            return;
        };
        if b.owned().is_empty() {
            if b.ty.needs_drop() {
                self.emit(row, Drop { value, cause });
            }
            return;
        }
        let due: Vec<_> = self
            .contents(slot)
            .filter(|piece| b.members.leaf(piece.index) && b.members[piece.index].drops())
            .collect();
        if !due.is_empty() {
            let at = self.emit(row, Drop { value, cause });
            self.parts.drops.insert(at, due);
        }
    }

    fn receipt(&self, slot: Slot) -> Check<Id> {
        self.present(Subject::root(slot))
    }

    // Evaluate the entire RHS first. It may have taken the named
    // value or changed what a still initialized pointer points at.
    fn install(&mut self, dest: &Target, value: Pending) -> Check<usize> {
        let row = dest.place.token.first.max(value.row.unwrap_or(0));
        self.before_store(dest, row)?;
        self.write(dest, row, value.input)?;
        Ok(row)
    }

    fn before_store(&mut self, dest: &Target, row: usize) -> Check<()> {
        let target = dest.place;
        match &dest.path {
            TargetPath::Binding => self.destroy(target.slot, row, Cause::Replace(target.slot)),
            TargetPath::Field(f) => {
                let slot = target.slot;
                self.owner(slot)?;
                let index = f.index;
                let family = self.f.bindings[slot].owned();
                if let State::Full(value) | State::Partial(value) = self.fields[slot][index] {
                    let due = self
                        .contents(slot)
                        .filter(|p| {
                            family.contains_path(Some(index), p.index)
                                && family.leaf(p.index)
                                && family[p.index].drops()
                        })
                        .collect::<Vec<_>>();
                    if !due.is_empty() {
                        let at = self.emit(
                            row,
                            Drop {
                                value,
                                cause: Cause::Field { slot, index },
                            },
                        );
                        self.parts.drops.insert(at, due);
                    }
                }
            }
            TargetPath::Through(field) => {
                let Kind::Mutable(t) = &self.f.bindings[target.slot].ty else {
                    return Err(Error::Carrier);
                };
                if field.as_ref().map_or_else(
                    || Kind::Value(t.clone()).needs_drop(),
                    |f| f.ty.needs_drop(),
                ) {
                    let receipt = self.receipt(target.slot)?;
                    self.emit(
                        row,
                        DropThrough {
                            target,
                            field: field.clone(),
                            receipt,
                        },
                    );
                }
            }
        }
        Ok(())
    }

    fn write(&mut self, dest: &Target, row: usize, input: Input) -> Check<()> {
        let target = dest.place;
        match &dest.path {
            TargetPath::Field(field) => {
                let slot = target.slot;
                let k = self.emit(
                    row,
                    WriteField {
                        target,
                        field: field.clone(),
                        input,
                    },
                );
                self.change(slot, field.index, State::Full(k))?;
            }
            TargetPath::Through(field) => {
                let receipt = self.receipt(target.slot)?;
                self.emit(
                    row,
                    Store {
                        target,
                        field: field.clone(),
                        receipt,
                        input,
                    },
                );
            }
            TargetPath::Binding => {
                // A let supplies its destination to its initializer.
                // Assignment instead evaluates to a saved operand.
                if target.token == self.f.bindings[target.slot].token {
                    if let Input::From(k) = input {
                        if let Load { direct, .. } = &mut self.events[k].action {
                            *direct = Some(target.slot);
                        }
                    }
                }
                let id = self.emit(row, Write { target, input });
                self.slots[target.slot] = State::Full(id);
                self.fields[target.slot].fill(State::Full(id));
            }
        }
        Ok(())
    }

    fn load(
        &mut self,
        source: Place,
        field: Option<Selection>,
        result: Kind,
        row: usize,
        implicit: bool,
    ) -> Check<Id> {
        let receipt = self.receipt(source.slot)?;
        Ok(self.emit(
            row,
            Load {
                source,
                field,
                receipt,
                result,
                implicit,
                direct: None,
            },
        ))
    }

    fn build(
        &mut self,
        e: &Expr,
        shape: &Shape,
        fields: &[Ingredient],
        replacing: Option<&Target>,
    ) -> Check<Pending> {
        let mut ready = Vec::with_capacity(fields.len());
        for item in fields {
            let pending = self.eval(&item.value)?;
            let element = match (pending.input, &item.constant) {
                (Input::From(id) | Input::Computed(id), None) => Element::Produced(id),
                (Input::Constant, Some((value, row))) => Element::Constant {
                    value: value.clone(),
                    cut: self.events.len(),
                    row: *row,
                },
                _ => return Err(Error::MissingResult),
            };
            ready.push(Contribution {
                field: item.field.clone(),
                element,
            });
        }
        let row = e.ungrouped.last;
        if let Some(dest) = replacing {
            self.before_store(dest, row)?;
        }
        let id = self.emit(
            row,
            Build {
                site: e.site,
                shape: shape.clone(),
                fields: ready,
                result: e.ty.clone(),
            },
        );
        Ok(Pending {
            input: Input::From(id),
            row: Some(row),
        })
    }

    // A tuple is the installing rvalue. It consumes its saved inputs
    // after the old drop. An ADT is a whole operand by that time.
    fn assign(&mut self, target: &Target, e: &Expr) -> Check<usize> {
        if let Form::Build { shape, fields } = &e.form {
            if shape.constructor == Constructor::Tuple {
                let value = self.build(e, shape, fields, Some(target))?;
                self.write(target, e.ungrouped.last, value.input)?;
                return Ok(e.ungrouped.last);
            }
        }
        let rhs = self.eval(e)?;
        self.install(target, rhs)
    }

    // Each operand is consumed exactly once. Ordinary literals do
    // not otherwise date a store, but a last literal dates its operation.
    fn argument(&mut self, e: &Expr) -> Check<(Input, usize)> {
        let pending = self.eval(e)?;
        let row = match (&e.form, pending.row) {
            (_, Some(row)) => row,
            (Form::Literal(site), _) => site.first,
            _ => return Err(Error::MissingResult),
        };
        Ok((pending.input, row))
    }

    fn compute(&mut self, e: &Expr, operator: Operator, args: &[Expr]) -> Check<Pending> {
        let mut row = e.site.first;
        let mut inputs = Vec::new();
        for arg in args {
            let (value, last) = self.argument(arg)?;
            inputs.push(value);
            row = last;
        }
        let id = self.emit(
            row,
            Compute {
                site: e.site,
                operator,
                kind: args[0].ty.clone(),
                args: inputs,
                result: e.ty.clone(),
            },
        );
        Ok(Pending {
            input: Input::Computed(id),
            row: Some(row),
        })
    }

    fn update(
        &mut self,
        e: &Expr,
        target: &Target,
        operator: Operator,
        value: &Expr,
    ) -> Check<Pending> {
        // A builtin compound assignment evaluates its right operand
        // before reading the current value of the target.
        let (right, row) = self.argument(value)?;
        let left = if let TargetPath::Through(field) = &target.path {
            self.load(target.place, field.clone(), value.ty.clone(), row, true)?
        } else {
            let field = match &target.path {
                TargetPath::Field(f) => Some(f.clone()),
                _ => None,
            };
            let receipt = self.present(target.place.subject(field.as_ref()))?;
            self.emit(
                row,
                Read {
                    source: target.place,
                    field,
                    receipt,
                    mode: Mode::Update,
                },
            )
        };
        let id = self.emit(
            row,
            Compute {
                site: e.site,
                operator,
                kind: value.ty.clone(),
                args: vec![Input::From(left), right],
                result: value.ty.clone(),
            },
        );
        self.install(
            target,
            Pending {
                input: Input::Computed(id),
                row: Some(row),
            },
        )?;
        Ok(Pending {
            input: Input::Constant,
            row: Some(row),
        })
    }

    fn eval(&mut self, e: &Expr) -> Check<Pending> {
        self.expression(e, None)
    }

    // Only the immediate expression can supply the anonymous unit
    // at a closing brace. No operand inherits that date.
    fn expression(&mut self, e: &Expr, unit_end: Option<usize>) -> Check<Pending> {
        match &e.form {
            Form::Block(b) => self
                .scope(b, &e.ty, Destination::Operand, false)?
                .ok_or(Error::MissingResult),
            Form::Literal(_) => Ok(Pending {
                input: Input::Constant,
                row: None,
            }),
            Form::Read {
                source: place,
                field,
            } => {
                let mode = if e.ty.moves() { Mode::Move } else { Mode::Copy };
                self.read(*place, field.as_ref(), mode)
            }
            Form::Share { source, field } => self.read(*source, field.as_ref(), Mode::Share),
            Form::Load { source, field } => {
                // In *(r) the base is still being supplied until ')'.
                // A surrounding pair in (*r) encloses a finished copy.
                let row = e.ungrouped.last;
                let k = self.load(*source, field.clone(), e.ty.clone(), row, false)?;
                Ok(Pending {
                    input: Input::From(k),
                    row: Some(row),
                })
            }
            Form::Borrow {
                source: place,
                field,
                access,
                forward,
            } => {
                let receipt = self.present(place.subject(field.as_ref()))?;
                let row = place.token.first;
                if access.kind == BorrowKind::Reserved {
                    self.observe(Observation::Reservation(place.slot));
                }
                let id = self.emit(
                    row,
                    Borrow {
                        source: *place,
                        field: field.clone(),
                        receipt,
                        access: *access,
                    },
                );
                if let Some(step) = forward {
                    self.forward(id, *step);
                }
                Ok(Pending {
                    input: Input::From(id),
                    row: Some(row),
                })
            }
            Form::Calculate { op, args } => self.compute(e, *op, args),
            Form::Update { target, op, value } => self.update(e, target, *op, value),
            Form::Build { shape, fields } => self.build(e, shape, fields, None),
            Form::Assign { target, value } => {
                let row = self.assign(target, value)?;
                Ok(Pending {
                    input: Input::Constant,
                    row: Some(row),
                })
            }
            Form::Format {
                path,
                definition,
                args,
                format,
            } => {
                let finish = e.ungrouped.last;
                let mut inputs = vec![];
                for (arg, row) in FormatInput::scheduled(args, finish) {
                    let input = match arg {
                        FormatInput::Address { source, field } => {
                            let receipt = if self.f.bindings[source.slot].members.is_empty() {
                                self.receipt(source.slot)?
                            } else {
                                self.present(source.subject(field.as_ref()))?
                            };
                            let base = &self.f.bindings[source.slot].ty;
                            let through = field.is_some() && base.is_reference();
                            let address = if through && matches!(base, Kind::Shared(_)) {
                                Read {
                                    source: *source,
                                    field: field.clone(),
                                    receipt,
                                    mode: Mode::Share,
                                }
                            } else {
                                Borrow {
                                    source: *source,
                                    field: field.clone(),
                                    receipt,
                                    access: Access {
                                        through,
                                        kind: BorrowKind::Shared,
                                    },
                                }
                            };
                            Input::From(self.emit(row, address))
                        }
                        FormatInput::Scalar(expr) => self.eval(expr)?.input,
                    };
                    inputs.push(input);
                }
                if !args.is_empty() {
                    self.emit(
                        finish,
                        Complete {
                            call: self.events.len() + 1,
                        },
                    );
                }
                let row = unit_end.unwrap_or(finish);
                let id = self.emit(
                    row,
                    Call {
                        path: *path,
                        definition: definition.clone(),
                        args: inputs,
                        result: e.ty.clone(),
                        format: Some(format.clone()),
                    },
                );
                Ok(Pending {
                    input: Input::From(id),
                    row: Some(row),
                })
            }
            Form::Call {
                path,
                definition,
                args,
                text,
            } => {
                let mut row = unit_end.unwrap_or(path.first);
                let mut inputs = Vec::new();
                if text.is_some() {
                    inputs.push(Input::Constant);
                }
                for arg in args {
                    let value = self.eval(arg)?;
                    if let Some(last) = value.row {
                        row = row.max(last);
                    }
                    inputs.push(value.input);
                }
                if args.iter().any(|a| a.ty.is_reference()) {
                    let call = self.events.len() + 1;
                    self.emit(e.ungrouped.last, Complete { call });
                    row = row.max(e.ungrouped.last);
                }
                let id = self.emit(
                    row,
                    Call {
                        path: *path,
                        definition: definition.clone(),
                        format: None,
                        args: inputs,
                        result: e.ty.clone(),
                    },
                );
                Ok(Pending {
                    input: Input::From(id),
                    row: Some(row),
                })
            }
        }
    }

    fn statement(&mut self, statement: &Statement, last: usize) -> Check<()> {
        match statement {
            Statement::Let { slot, value } => {
                let slot = *slot;
                let token = self.f.bindings[slot].token;
                let target = Place { slot, token };
                match value {
                    Some(Expr {
                        form: Form::Block(inner),
                        ty,
                        ..
                    }) => {
                        self.scope(inner, ty, Destination::Local(target), false)?;
                    }
                    Some(e) => {
                        let value = self.eval(e)?;
                        self.install(&Target::direct(target), value)?;
                    }
                    None => {
                        self.emit(token.first, Empty { slot });
                    }
                }
                if self.f.bindings[slot].ty.is_reference() {
                    if let Some(init) = value {
                        let State::Full(receipt) = self.slots[slot] else {
                            return Err(Error::Carrier);
                        };
                        let row = match &init.form {
                            Form::Block(b) => b.block.last,
                            _ => self.events[receipt].row,
                        };
                        self.emit(row, Inspect { slot, receipt });
                    }
                }
                self.active.push(slot);
            }
            Statement::Evaluate(e) => {
                let result = self.eval(e)?;
                if e.ty.marked_result() {
                    let Input::From(value) = result.input else {
                        return Err(Error::MissingResult);
                    };
                    let end = if e.ty.needs_drop() {
                        Drop {
                            value,
                            cause: Cause::Discard,
                        }
                    } else {
                        Unused { value }
                    };
                    self.emit(last, end);
                }
            }
        }
        Ok(())
    }

    fn forward(&mut self, id: Id, step: super::written::Forwarding) {
        self.forwarded.entry(id).or_default().push(Forward {
            kind: step.kind,
            storage: step.storage,
            cut: self.events.len(),
        });
    }

    fn deliver(&mut self, dest: Destination, ty: &Kind, result: Pending) -> Check<Option<Pending>> {
        match dest {
            Destination::Operand => return Ok(Some(result)),
            Destination::Local(target) => {
                self.install(&Target::direct(target), result)?;
            }
            Destination::Caller => {
                if *ty != Kind::UNIT || result.input != Input::Constant {
                    let row = result.row.ok_or(Error::MissingResult)?;
                    self.emit(
                        row,
                        Return {
                            input: result.input,
                        },
                    );
                }
            }
        }
        Ok(None)
    }

    fn scope(
        &mut self,
        body: &Scope,
        ty: &Kind,
        dest: Destination,
        outer: bool,
    ) -> Check<Option<Pending>> {
        let base = if outer { 0 } else { self.active.len() };
        let mut last = body.block.first;
        for s in &body.statements {
            self.gap(last, s.site.first);
            self.statement(&s.action, s.site.last)?;
            last = s.site.last;
        }
        let end = body.block.last;
        let after = *ty == Kind::UNIT && body.return_end().is_none();
        if let Some(extent) = body.tail_extent() {
            self.gap(last, extent.first);
            last = extent.last;
        }
        // A tail normally inherits the destination, so its receipt
        // precedes the inner destructions. An adjusted block first
        // fills a private place. Only the reborrow reaches dest.
        let inner = if body.outgoing.is_some() {
            Destination::Operand
        } else {
            dest
        };
        let mut pending = if let Some(Expr {
            form: Form::Block(child),
            ..
        }) = &body.tail
        {
            let pending = self.scope(child, ty, inner, false)?;
            if after {
                self.gap(last, end);
            }
            pending
        } else {
            let unit_end = (*ty == Kind::UNIT && !outer).then_some(end);
            let mut result = match &body.tail {
                Some(e) => self.expression(e, unit_end)?,
                None => Pending {
                    input: Input::Constant,
                    row: None,
                },
            };
            // For a direct unit tail the edit includes a semicolon. It
            // evaluates the tail but intercepts its outward delivery.
            if after {
                self.gap(last, end);
            }
            if unit_end.is_some() && result.input == Input::Constant {
                result.row = unit_end;
            } else if let Some(Expr {
                form: Form::Literal(site),
                ..
            }) = &body.tail
            {
                result.row = Some(site.first);
            }
            self.deliver(inner, ty, result)?
        };
        let slots = self.active.split_off(base);
        for &slot in slots.iter().rev() {
            self.destroy(slot, end, Cause::Exit(slot));
            if slot >= self.f.parameters && self.f.bindings[slot].ty.is_mutable_reference() {
                self.emit(end, Retire { slot });
            }
        }
        self.closes.push(Close {
            block: body.block,
            statements: body
                .statements
                .iter()
                .map(|s| s.site)
                .chain(body.tail_extent())
                .collect(),
            slots,
            cut: self.events.len(),
            outer,
        });
        // The supplying occurrence keeps its own date. Its consumer
        // cannot run until after the block's last effect.
        if let Some(p) = &mut pending {
            p.row = Some(end);
        }
        if let Some(step) = body.outgoing {
            let value = pending.ok_or(Error::MissingResult)?;
            let Input::From(operand) = value.input else {
                return Err(Error::Carrier);
            };
            self.forward(operand, step);
            return self.deliver(dest, ty, value);
        }
        Ok(pending)
    }
}

pub(super) fn evaluate(f: &Function) -> Check<Paths<History>> {
    let mut frame = Frame {
        f,
        slots: vec![State::Empty; f.bindings.len()],
        fields: f
            .bindings
            .iter()
            .map(|b| vec![State::Empty; b.owned().len()])
            .collect(),
        parts: Parts::default(),
        active: (0..f.parameters).collect(),
        events: vec![],
        cuts: vec![],
        forwarded: Default::default(),
        closes: vec![],
    };
    for slot in 0..f.parameters {
        let id = frame.emit(f.bindings[slot].token.first, Enter { slot });
        frame.slots[slot] = State::Full(id);
        frame.fields[slot].fill(State::Full(id));
    }
    frame.scope(&f.body, &f.result, Destination::Caller, true)?;
    let mut shared = carriers::predict(f, &frame.events, &frame.closes)?;
    shared.forwarded = frame.forwarded;
    carriers::contents(f, &frame.events, &mut shared)?;
    frame.parts.exit = frame
        .fields
        .into_iter()
        .enumerate()
        .filter(|(_, states)| !states.is_empty())
        .collect();
    Ok(Paths::straight(History {
        parts: frame.parts,
        gaps: answer(f, &frame.events, frame.cuts, &mut shared)?,
        shared,
        exit: frame.slots,
        closes: frame.closes,
        events: frame.events,
    }))
}

// Scan each suffix only as far as the following cut. A write erases
// dependency on the old value. A later drop is never a demand for it.
fn answer(f: &Function, events: &[Event], cuts: Vec<Cut>, shared: &mut Shared) -> Check<Vec<Gap>> {
    #[derive(Clone, Copy, PartialEq)]
    enum Next {
        Demand,
        Store,
    }
    let mut next = vec![None; f.bindings.len()];
    let mut later: Vec<_> = f
        .bindings
        .iter()
        .map(|b| vec![None; b.owned().len()])
        .collect();
    let mut end = events.len();
    let mut gaps = Vec::with_capacity(cuts.len());
    for cut in cuts.into_iter().rev() {
        for event in events[cut.at..end].iter().rev() {
            match &event.action {
                Read { source, field, .. } | Borrow { source, field, .. } => {
                    next[source.slot] = Some(Next::Demand);
                    let members = f.bindings[source.slot].owned();
                    for (i, need) in later[source.slot].iter_mut().enumerate() {
                        if members.meet(field.as_ref().map(|s| s.index), Some(i)) {
                            *need = Some(Next::Demand);
                        }
                    }
                }
                Load { source, .. }
                | Store { target: source, .. }
                | DropThrough { target: source, .. } => next[source.slot] = Some(Next::Demand),
                Inspect { slot, .. } => next[*slot] = Some(Next::Demand),
                WriteField { target, field, .. } => {
                    // An inserted move of the whole would prevent this
                    // store. Taking just its destination is repaired.
                    next[target.slot] = Some(Next::Demand);
                    let members = f.bindings[target.slot].owned();
                    for (i, need) in later[target.slot].iter_mut().enumerate() {
                        if members.contains_path(Some(field.index), i) {
                            *need = Some(Next::Store);
                        } else if members.contains_path(Some(i), field.index) {
                            *need = Some(Next::Demand);
                        }
                    }
                }
                Write { target, .. } => {
                    next[target.slot] = Some(Next::Store);
                    later[target.slot].fill(Some(Next::Store));
                }
                Enter { .. }
                | Retire { .. }
                | Empty { .. }
                | Compute { .. }
                | Build { .. }
                | Complete { .. }
                | Call { .. }
                | Return { .. }
                | Unused { .. }
                | Drop { .. } => {}
            }
        }
        end = cut.at;
        let mut meanings = std::collections::BTreeMap::new();
        let mut waiting = std::collections::BTreeMap::<Slot, Vec<Demand>>::new();
        for (&slot, &state) in cut.active.iter().zip(&cut.states) {
            meanings.insert(&f.bindings[slot].name, slot);
            if next[slot] != Some(Next::Demand) {
                continue;
            }
            let State::Full(receipt) = state else {
                continue;
            };
            if let Some(Reference {
                origin: Origin::Issue(issue),
                ..
            }) = shared.references.get(&receipt)
            {
                for k in shared.lineage(*issue) {
                    let owner = shared.loans[&k].owner;
                    if cut.active.binary_search(&owner).is_ok() {
                        waiting.entry(owner).or_default().push(Demand {
                            issue: k,
                            by: Holder::Named { slot, receipt },
                        });
                    }
                }
            }
        }
        // A saved operand can outlive the spelling it came from.
        for (&operand, &saved) in &shared.arguments {
            let call = saved.call;
            if operand < cut.at && cut.at < call {
                for issue in shared.kept(saved) {
                    let owner = shared.loans[&issue].owner;
                    if cut.active.binary_search(&owner).is_ok() {
                        waiting.entry(owner).or_default().push(Demand {
                            issue,
                            by: Holder::Argument { operand, call },
                        });
                    }
                }
            }
        }
        // Ask the same question just before the receiver is
        // evaluated, even on one line with no editable break.
        let (first, last) = match cut.why {
            Observation::Break { first, last } => (first, last),
            Observation::Reservation(owner) => {
                if let Some(readers) = waiting.remove(&owner) {
                    let mut receipts = Vec::new();
                    let reserved = shared.loans[&cut.at].place();
                    for d in readers {
                        if !shared.loans[&d.issue]
                            .place()
                            .overlaps(reserved, &f.bindings[reserved.slot].members)
                        {
                            continue;
                        }
                        // An older pending argument would need this
                        // place through the activation, which conflicts.
                        let Holder::Named { receipt, .. } = d.by else {
                            return Err(Error::Carrier);
                        };
                        if shared.references[&receipt].origin != Origin::Issue(d.issue)
                            || !matches!(events[d.issue].action,Borrow{access,..}
                                if access.kind==BorrowKind::Shared)
                        {
                            return Err(Error::Carrier);
                        }
                        receipts.push(receipt);
                    }
                    if !receipts.is_empty() {
                        shared.at_reservation.insert(cut.at, receipts);
                    }
                }
                continue;
            }
        };
        let slots = cut
            .active
            .iter()
            .zip(cut.states.into_iter().zip(cut.fields))
            .map(|(&slot, (state, children))| {
                let binding = &f.bindings[slot];
                let current = meanings[&binding.name];
                let visible = current == slot;
                let invalid = match state {
                    State::Full(receipt) => shared.references.get(&receipt).and_then(|r| r.lost),
                    _ => None,
                }
                .filter(|loss| match *loss {
                    Loss::Move(k)
                    | Loss::Replace(k)
                    | Loss::Borrow(k)
                    | Loss::Activation(k)
                    | Loss::Read(k)
                    | Loss::SharedBorrow(k)
                    | Loss::Reservation(k)
                    | Loss::Update(k) => k < cut.at,
                    Loss::Close(owner) => f.bindings[owner].scope.last < first,
                });
                let demands = waiting.remove(&slot).unwrap_or_default();
                let free = demands.is_empty();
                let access = |d: &Demand| match events[d.issue].action {
                    Borrow { access, .. } => access,
                    _ => unreachable!("a demand requires a loan"),
                };
                let read = visible
                    && matches!(state, State::Full(_))
                    && invalid.is_none()
                    && demands
                        .iter()
                        .all(|d| access(d).kind != BorrowKind::Mutable);
                let through = binding.ty.is_mutable_reference().then_some(Through {
                    read,
                    write: free && read,
                });
                // Replacing a pointer itself is shallow. A borrow of
                // *r blocks moving r but permits giving r a new value.
                let slot_free = demands.iter().all(|d| access(d).through);
                // A hole in a sibling does not obstruct this place.
                // A missing parent prevents a field assignment even
                // if every other answer is the same as at a partial root.
                let installed = matches!(state, State::Full(_) | State::Partial(_));
                let indirect = binding.ty.is_reference();
                let writable = binding.fields_mutable();
                let fields = binding
                    .members
                    .iter()
                    .enumerate()
                    .map(|(i, member)| {
                        // Reaching a child through r needs r's own
                        // receipt, even when a sibling is lent out.
                        let child = if indirect { state } else { children[i] };
                        let usable = visible && member.visible;
                        let place = Subject::member(slot, i);
                        let held: Vec<_> = demands
                            .iter()
                            .copied()
                            .filter(|d| {
                                shared.loans[&d.issue]
                                    .place()
                                    .overlaps(place, &binding.members)
                            })
                            .collect();
                        let read = usable
                            && invalid.is_none()
                            && matches!(child, State::Full(_))
                            && held.iter().all(|d| access(d).kind != BorrowKind::Mutable);
                        let free = held.is_empty();
                        Answer {
                            state: child,
                            fields: vec![],
                            hidden_by: (!visible).then_some(current),
                            demands: held,
                            invalid,
                            read,
                            exclusive: read && free && writable,
                            through: None,
                            take: member.moves().then_some(
                                !indirect && read && free && later[slot][i] != Some(Next::Demand),
                            ),
                            assign: installed
                                && usable
                                && free
                                && writable
                                && invalid.is_none()
                                && (indirect
                                    || binding.members.parent_of(i).is_none_or(|p| {
                                        matches!(children[p], State::Full(_) | State::Partial(_))
                                    })),
                        }
                    })
                    .collect();
                Answer {
                    fields,
                    through,
                    invalid,
                    demands,
                    state,
                    hidden_by: (!visible).then_some(current),
                    read,
                    exclusive: free && read && binding.mutable,
                    take: binding
                        .ty
                        .moves()
                        .then_some(free && read && next[slot] != Some(Next::Demand)),
                    assign: slot_free
                        && visible
                        && (binding.mutable || (state == State::Empty && next[slot].is_none())),
                }
            })
            .collect();
        gaps.push(Gap {
            first,
            last,
            cut: cut.at,
            active: cut.active,
            slots,
        });
    }
    gaps.reverse();
    Ok(gaps)
}
