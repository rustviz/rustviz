//! Interpret only the typed, accepted source. MIR, compiler storage
//! lifetimes and the picture cannot contribute an answer here.
use super::{
    history::{Action::*, *},
    paths::{Choice, Path},
    written::{
        Action as Statement, Expr, Form, FormatInput, Function, Ingredient, Outgoing, Place, Scope,
        Slot, Target, TargetPath, Unpack,
    },
    Kind, Paths, Site,
};
use serde::Serialize;

mod carriers;
mod choices;
mod destruction;

#[derive(Debug, Serialize)]
pub(super) enum Error {
    Choices,
    MissingReceipt(Slot),
    MissingResult,
    Carrier,
}

type Check<T> = Result<T, Error>;

// A pending operand belongs to one parent. It is deliberately neither
// Copy nor Clone. Its ID survives later arguments changing the slot.
struct Pending {
    // An adjustment can leave this address in flight through
    // any number of scope exits. Keep its selected supplier.
    arm_value: Option<(Site, usize)>,
    input: Input,
    // Some effects produce unit without carrying a value from a
    // previous event. Their row still constrains the enclosing store.
    row: Option<usize>,
}

#[derive(Clone, Copy)]
enum Destination {
    Local(Place, Site),
    Temporary(Site),
    Caller,
    Operand,
}

// A fresh binding, a temporary or the caller's result slot can
// be supplied in an arm. Each starts a separate destination,
// even in an arm supplying some other, outer slot.
struct Delivery {
    destination: Destination,
    through_choice: bool,
}

type Deferred = Option<(Delivery, Outgoing)>;

impl Delivery {
    fn deferred(self, adjustment: Option<Outgoing>) -> (Self, Deferred) {
        match adjustment {
            Some(step) => (
                Self {
                    destination: Destination::Operand,
                    through_choice: self.through_choice,
                },
                Some((self, step)),
            ),
            None => (self, None),
        }
    }

    fn direct(destination: Destination) -> Self {
        Self {
            destination,
            through_choice: false,
        }
    }
}

struct Cut {
    inline: Option<usize>,
    first: usize,
    last: usize,
    at: usize,
    active: Vec<Slot>,
    states: Vec<State>,
    fields: Vec<Vec<State>>,
}

struct Frame<'a> {
    f: &'a Function,
    prefix: Vec<usize>,
    turns: Vec<Turn>,
    slots: Vec<State>,
    fields: Vec<Vec<State>>,
    parts: Parts,
    active: Vec<Slot>,
    // A match temporary can outlast the decision, including
    // the inspection of a let that receives its result.
    subjects: Vec<Slot>,
    closes: Vec<Close>,
    events: Vec<Event>,
    forwarded: std::collections::BTreeMap<Id, Vec<Forward>>,
    cuts: Vec<Cut>,
    // Temporary columns follow all declarations, in destruction
    // order. A statement can borrow just one such value.
    next_temporary: Slot,
    borrowed: Option<Id>,
    slices: std::collections::BTreeSet<Id>,
}

impl Frame<'_> {
    fn emit(&mut self, row: usize, action: Action) -> Id {
        let id = self.events.len();
        if matches!(
            action,
            Drop {
                cause: Cause::Discard,
                ..
            }
        ) {
            self.next_temporary += 1;
        }
        self.events.push(Event {
            row,
            action,
            arm_value: None,
        });
        id
    }

    fn observe(&mut self, first: usize, last: usize, inline: Option<usize>) {
        // Lookup and edit answers use lexical numbers. An outer
        // @ name can be installed after a higher-numbered name.
        let mut active = self.active.clone();
        active.sort_unstable();
        self.cuts.push(Cut {
            inline,
            first,
            last,
            at: self.events.len(),
            states: active.iter().map(|&slot| self.slots[slot]).collect(),
            fields: active
                .iter()
                .map(|&slot| self.fields[slot].clone())
                .collect(),
            active,
        });
    }

    fn gap(&mut self, previous: usize, next: usize, left: Option<Site>) {
        if previous < next {
            let f = self.f;
            let mut first = previous + 1;
            for &row in f.in_comment.range(first..=next) {
                if first < row {
                    self.observe(first, row - 1, None);
                }
                first = row + 1;
            }
            if first <= next {
                self.observe(first, next, None);
            }
        }
        // An ungrouped block can be complete before a detached
        // semicolon. A line start can precede it, but an inline
        // insertion follows the whole written statement.
        if let Some(item) = left.filter(|s| s.last == next) {
            self.observe(next, next, Some(item.end));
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
        let kept = self
            .contents(slot)
            .filter(|p| !members.sum() || members[p.index].path[0] == members[i].path[0])
            .collect();
        self.parts.remaining.insert(self.events.len() - 1, kept);
        Ok(())
    }

    fn read(&mut self, source: Place, field: Option<&Selection>, mode: Mode) -> Check<Pending> {
        let place = source.subject(field);
        let slot = source.slot;
        let receipt = self.present(place)?;
        let row = source.date().first;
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
                if self.f.bindings[slot].drop_owner(index).is_some() {
                    return Err(Error::MissingReceipt(slot));
                }
                self.change(slot, index, hole)?;
            } else {
                self.slots[slot] = hole;
                self.fields[slot].fill(hole);
            }
        }
        Ok(Pending {
            arm_value: None,
            input: Input::From(id),
            row: Some(row),
        })
    }

    fn destroy(&mut self, slot: Slot, row: usize, cause: Cause) {
        let b = &self.f.bindings[slot];
        let (State::Full(value) | State::Partial(value)) = self.slots[slot] else {
            return;
        };
        // Reserve a position even for a candidate that will leave
        // no retained instruction. Its style is shared by all arrivals.
        if b.owned().is_empty() || b.owned().sum() || b.ty.destructor() {
            if b.ty.needs_drop() {
                self.emit(row, Drop { value, cause });
            }
            return;
        }
        let due: Vec<_> = self
            .contents(slot)
            .filter(|piece| b.members.unit(None, piece.index))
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
    fn install(&mut self, dest: &Target, value: Pending, rhs: Site) -> Check<usize> {
        // A let can receive directly from a tail, before the
        // initializer's block closes. Assignment consumes a saved
        // operand and must wait for the entire right side.
        let row = if dest.place.token == self.f.bindings[dest.place.slot].token {
            value.row.unwrap_or(rhs.last)
        } else {
            rhs.last
        };
        self.before_store(dest, row)?;
        self.write(dest, row, value.input, rhs)?;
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
                        .filter(|p| family.unit(Some(index), p.index))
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

    fn write(&mut self, dest: &Target, row: usize, input: Input, rhs: Site) -> Check<()> {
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
                        rhs,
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
                let id = self.emit(row, Write { target, input, rhs });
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
        base_end: Option<usize>,
    ) -> Check<Id> {
        let receipt = self.receipt(source.slot)?;
        Ok(self.emit(
            row,
            Load {
                source,
                field,
                receipt,
                result,
                implicit: base_end.is_none(),
                base_end: base_end.unwrap_or(source.token.end),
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
        // A tuple assembled by the store consumes its fields
        // after the old drop, on the row of the installation.
        let row = if let Some(dest) = replacing {
            self.before_store(dest, e.site.last)?;
            e.site.last
        } else {
            e.ungrouped.last
        };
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
            arm_value: None,
            input: Input::From(id),
            row: Some(row),
        })
    }

    // A tuple is the installing rvalue. It consumes its saved inputs
    // after the old drop. An ADT is a whole operand by that time.
    fn assign(&mut self, target: &Target, e: &Expr, rhs: Site) -> Check<usize> {
        if let Form::Build { shape, fields } = &e.form {
            if shape.constructor == Constructor::Tuple {
                let value = self.build(e, shape, fields, Some(target))?;
                self.write(target, e.site.last, value.input, e.site)?;
                return Ok(e.site.last);
            }
        }
        if let Form::Choose { .. } = &e.form {
            if e.ty.is_reference() {
                // Even if the address itself is ready in the arm,
                // the last move to this binding waits for the join.
                if !matches!(target.path, TargetPath::Binding) {
                    return Err(Error::MissingResult);
                }
                let value = self
                    .branch(e, e.site, Delivery::direct(Destination::Operand))?
                    .ok_or(Error::MissingResult)?;
                let (leaf, _) = value.arm_value.ok_or(Error::MissingResult)?;
                let row = self.install(target, value, rhs)?;
                let id = self.receipt(target.place.slot)?;
                self.events[id].arm_value = Some(leaf);
                return Ok(row);
            }
        }
        let value = self.operand(e)?;
        self.install(target, value, rhs)
    }

    // An immediate choice fills the operand before closing the arm.
    // Its consumer can be an assignment, a built-in update or a call.
    fn operand(&mut self, e: &Expr) -> Check<Pending> {
        if let Form::Choose { .. } = &e.form {
            self.branch(e, e.site, Delivery::direct(Destination::Temporary(e.site)))?
                .ok_or(Error::MissingResult)
        } else {
            self.eval(e)
        }
    }

    fn compute(&mut self, e: &Expr, operator: Operator, args: &[Expr]) -> Check<Pending> {
        let row = e.ungrouped.last;
        let mut inputs = Vec::new();
        for arg in args {
            inputs.push(self.eval(arg)?.input);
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
            arm_value: None,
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
        let right = self.operand(value)?.input;
        let row = value.site.last;
        let left = if let TargetPath::Through(field) = &target.path {
            self.load(target.place, field.clone(), value.ty.clone(), row, None)?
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
                arm_value: None,
                input: Input::Computed(id),
                row: Some(row),
            },
            value.site,
        )?;
        Ok(Pending {
            arm_value: None,
            input: Input::Constant,
            row: Some(row),
        })
    }

    fn eval(&mut self, e: &Expr) -> Check<Pending> {
        self.expression(e, None)
    }

    // A call can supply anonymous unit at a closing brace or
    // a temporary at a variant test. No operand inherits that date.
    fn expression(&mut self, e: &Expr, due: Option<usize>) -> Check<Pending> {
        match &e.form {
            Form::Choose { .. } | Form::Arm { .. } | Form::Block(_) => self
                .arm(e, Delivery::direct(Destination::Operand))?
                .ok_or(Error::MissingResult),
            Form::Literal(_) => Ok(Pending {
                arm_value: None,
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
            // The following Write is the copy through this result.
            Form::Element(call) => self.expression(call, due),
            Form::Share { source, field } => self.read(*source, field.as_ref(), Mode::Share),
            Form::Load { source, field } => {
                // In *(r) the base is still being supplied until ')'.
                // A surrounding pair in (*r) encloses a finished copy.
                let row = e.ungrouped.last;
                let k = self.load(
                    *source,
                    field.clone(),
                    e.ty.clone(),
                    row,
                    Some(e.ungrouped.end),
                )?;
                Ok(Pending {
                    arm_value: None,
                    input: Input::From(k),
                    row: Some(row),
                })
            }
            Form::BorrowTemporary(value) => {
                let Input::From(receipt) = self.eval(value)?.input else {
                    return Err(Error::MissingResult);
                };
                if self.borrowed.replace(receipt).is_some() {
                    return Err(Error::Carrier);
                }
                let row = self.events[receipt].row;
                let id = self.emit(
                    row,
                    Borrow {
                        source: Place::named(self.next_temporary, e.site),
                        receipt,
                        field: None,
                        access: Access::SHARED,
                    },
                );
                Ok(Pending {
                    arm_value: None,
                    input: Input::From(id),
                    row: Some(row),
                })
            }
            Form::Slice(value) => {
                let p = self.expression(value, due)?;
                let Input::From(operand) = p.input else {
                    return Err(Error::Carrier);
                };
                if !self.slices.insert(operand) {
                    return Err(Error::Carrier);
                }
                Ok(p)
            }
            Form::Borrow {
                source: place,
                field,
                access,
                forward,
            } => {
                let receipt = self.present(place.subject(field.as_ref()))?;
                let row = place.date().first;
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
                    arm_value: None,
                    input: Input::From(id),
                    row: Some(row),
                })
            }
            Form::Calculate { op, args } => self.compute(e, *op, args),
            Form::Update { target, op, value } => self.update(e, target, *op, value),
            Form::Build { shape, fields } => self.build(e, shape, fields, None),
            Form::Assign { target, value, rhs } => {
                let row = self.assign(target, value, *rhs)?;
                Ok(Pending {
                    arm_value: None,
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
                let row = due.unwrap_or(finish);
                let id = self.emit(
                    row,
                    Call {
                        path: *path,
                        definition: definition.clone(),
                        args: inputs,
                        result: e.ty.clone(),
                        format: Some(format.clone()),
                        slice_of: None,
                        range: None,
                        requires: vec![],
                    },
                );
                Ok(Pending {
                    arm_value: None,
                    input: Input::From(id),
                    row: Some(row),
                })
            }
            Form::Call {
                path,
                definition,
                args,
                selected,
                slice_of,
                range,
                text,
            } => {
                // Inputs are supplied at their own uses. The
                // result waits even for an unmarked final argument.
                let row = due.unwrap_or(e.ungrouped.last);
                let mut inputs = Vec::new();
                if text.is_some() {
                    inputs.push(Input::Constant);
                }
                for arg in args {
                    inputs.push(self.operand(arg)?.input);
                }
                if args.iter().any(|a| a.ty.is_reference()) {
                    let call = self.events.len() + 1;
                    self.emit(e.ungrouped.last, Complete { call });
                }
                let id = self.emit(
                    row,
                    Call {
                        path: *path,
                        definition: definition.clone(),
                        format: None,
                        slice_of: *slice_of,
                        range: *range,
                        requires: selected
                            .iter()
                            .map(|&position| RequiredInput {
                                position,
                                site: args[position].site,
                            })
                            .collect(),
                        args: inputs,
                        result: e.ty.clone(),
                    },
                );
                Ok(Pending {
                    arm_value: None,
                    input: Input::From(id),
                    row: Some(row),
                })
            }
        }
    }

    fn deliver(
        &mut self,
        mut result: Pending,
        dest: Delivery,
        ty: &Kind,
        leaf: Option<&Expr>,
    ) -> Check<Option<Pending>> {
        if result.row.is_none() {
            if let Some(Expr {
                form: Form::Literal(token),
                ..
            }) = leaf
            {
                result.row = Some(token.first);
            }
        }
        if dest.through_choice && result.arm_value.is_none() {
            result.arm_value = Some((
                leaf.ok_or(Error::MissingResult)?.site,
                result.row.ok_or(Error::MissingResult)?,
            ));
        }
        let selected = result.arm_value.map(|(site, _)| site);
        let receipt = match dest.destination {
            Destination::Operand => return Ok(Some(result)),
            Destination::Temporary(choice) => {
                // With no producing event the sign for a string
                // literal belongs at its token, even for a late save.
                let row = if ty.is_reference() && result.input == Input::Constant {
                    result.arm_value.map(|(_, row)| row)
                } else {
                    result.row
                }
                .ok_or(Error::MissingResult)?;
                let value = self.emit(
                    row,
                    Save {
                        choice,
                        input: result.input,
                        result: ty.clone(),
                    },
                );
                self.events[value].arm_value = Some(selected.ok_or(Error::MissingResult)?);
                return Ok(Some(Pending {
                    arm_value: None,
                    input: Input::From(value),
                    row: Some(row),
                }));
            }
            Destination::Local(target, rhs) => {
                self.install(&Target::direct(target), result, rhs)?;
                let State::Full(id) = self.slots[target.slot] else {
                    return Err(Error::MissingResult);
                };
                id
            }
            Destination::Caller => {
                if *ty == Kind::UNIT && result.input == Input::Constant {
                    return Ok(None);
                }
                // The receipt can wait for a join. The date on the
                // page still belongs to the supplying expression.
                let row = result
                    .arm_value
                    .map(|(_, row)| row)
                    .or(result.row)
                    .ok_or(Error::MissingResult)?;
                self.emit(
                    row,
                    Return {
                        input: result.input,
                    },
                )
            }
        };
        self.events[receipt].arm_value = selected;
        Ok(None)
    }

    fn resume(
        &mut self,
        deferred: Deferred,
        pending: Option<Pending>,
        ty: &Kind,
    ) -> Check<Option<Pending>> {
        let Some((dest, step)) = deferred else {
            return Ok(pending);
        };
        let value = pending.ok_or(Error::MissingResult)?;
        if let Outgoing::Reborrow(step) = step {
            let Input::From(operand) = value.input else {
                return Err(Error::Carrier);
            };
            self.forward(operand, step);
        }
        self.deliver(value, dest, ty, None)
    }

    fn mention(&mut self, source: Place, pattern: Site) -> Check<()> {
        let slot = source.slot;
        let (receipt, former) = match self.slots[slot] {
            State::Full(id) | State::Partial(id) => (Some(id), None),
            State::Moved(k) if self.f.bindings[slot].ty.is_mutable_reference() => {
                let Read {
                    receipt,
                    mode: Mode::Move,
                    ..
                } = self.events[k].action
                else {
                    return Err(Error::Carrier);
                };
                (None, Some(receipt))
            }
            State::Empty | State::Moved(_) => (None, None),
        };
        self.emit(
            source.token.first,
            Mention {
                source,
                pattern,
                receipt,
                former,
            },
        );

        Ok(())
    }

    /// Evaluate an arm or a block tail in the caller's destination.
    /// A lone wildcard enters its body on this very path. Even a
    /// place with no current receipt is a valid subject.
    fn arm(&mut self, e: &Expr, dest: Delivery) -> Check<Option<Pending>> {
        match &e.form {
            Form::Block(b) => self.scope(b, &e.ty, dest, false),
            Form::Choose { .. } => {
                let value = self.branch(e, e.site, dest)?;
                self.expire(e.site.end);
                Ok(value)
            }
            Form::Arm { plan, scope, body } => {
                let base = self.active.len();
                self.unpack(plan)?;
                let mut dest = dest;
                dest.through_choice = e.ty != Kind::UNIT;
                let value = self.arm(body, dest)?;
                if !plan.bindings.is_empty() {
                    self.close(base, *scope, true, false, vec![]);
                }
                Ok(value)
            }
            _ => {
                let value = self.eval(e)?;
                self.deliver(value, dest, &e.ty, Some(e))
            }
        }
    }

    fn branch(&mut self, e: &Expr, completed: Site, mut dest: Delivery) -> Check<Option<Pending>> {
        let Form::Choose {
            setup,
            test,
            negated,
            arms,
            outgoing,
        } = &e.form
        else {
            return Err(Error::Choices);
        };
        if let Some(s) = setup {
            let slot = s.slot;
            let value = self.eval(&s.input)?;
            let target = Place::named(slot, self.f.bindings[slot].token);
            self.install(&Target::direct(target), value, s.input.site)?;
            self.subjects.push(slot);
        }
        let input = match (&test.form, test.ty.marked_result()) {
            (Form::Read { source, field }, true) => {
                self.read(*source, field.as_ref(), Mode::Discriminant)?
            }
            (Form::Call { .. }, true) => self.expression(test, Some(test.ungrouped.last))?,
            _ => self.eval(test)?,
        }
        .input;
        let index = self.turns.len();
        let ordinal = self.prefix.get(index).copied().unwrap_or(0);
        let (arm, trial) = if arms[0].candidates.is_empty() {
            (ordinal, None)
        } else {
            let mut rest = ordinal;
            let (i, j, selected) = arms
                .iter()
                .enumerate()
                .flat_map(|(i, a)| a.candidates.iter().enumerate().map(move |(j, c)| (i, j, c)))
                .find(|(_, _, candidate)| {
                    if rest < candidate.ways() {
                        return true;
                    }
                    rest -= candidate.ways();
                    false
                })
                .ok_or(Error::Choices)?;
            let choice = Choice {
                test: test.site,
                arm: ordinal,
                arity: arms.iter().map(|a| a.ways()).sum(),
            };
            let mut bit = selected.ways();
            let tests = selected
                .checks
                .iter()
                .filter_map(|s| {
                    if s.optional {
                        bit >>= 1;
                        if rest & bit == 0 {
                            return None;
                        }
                    }
                    Some(s.test.clone())
                })
                .collect();
            (
                i,
                Some(Trial {
                    choice,
                    member: (arms[i].candidates.len() > 1).then_some(j),
                    tests,
                }),
            )
        };

        let fork = Fork {
            extent: e.site,
            join: e.ungrouped.last,
            test: negated.unwrap_or(test.site),
            arms: arms
                .iter()
                .map(|a| Arm {
                    label: a.label,
                    options: if a.candidates.len() > 1 {
                        a.candidates.iter().map(|c| c.selector).collect()
                    } else {
                        vec![]
                    },
                    body: a.body.as_ref().map(|b| b.site),
                })
                .collect(),
        };
        self.turns.push(Turn {
            fork,
            trial,
            arm,
            input,
            start: self.events.len(),
            end: 0,
        });
        // Testing a temporary inspects the tag and leaves the
        // whole value to be destroyed. In 2024 the failure edge
        // of an if let leaves that scope before the next arm.
        let (before, after, joined) =
            if matches!(test.form, Form::Call { .. }) && test.ty.needs_drop() {
                let Input::From(value) = self.turns[index].input else {
                    return Err(Error::MissingResult);
                };
                let end = |completed: Site| {
                    Some((
                        completed.last,
                        Drop {
                            value,
                            cause: Cause::Test {
                                turn: index,
                                completed,
                            },
                        },
                    ))
                };
                match arms[0].label {
                    Label::Let { .. } => {
                        let d = end(arms[0].body.as_ref().ok_or(Error::Choices)?.site);
                        if arm == 0 {
                            (None, d, None)
                        } else {
                            (d, None, None)
                        }
                    }
                    Label::Case { .. } => (None, None, end(completed)),
                    _ => return Err(Error::Choices),
                }
            } else {
                (None, None, None)
            };
        let conditional = setup
            .as_ref()
            .filter(|_| matches!(arms[0].label, Label::Let { .. }));
        if let Some(s) = conditional.filter(|_| arm != 0) {
            self.expire(self.f.bindings[s.slot].scope.end);
        }
        if let Some((row, d)) = before {
            self.emit(row, d);
        }
        dest.through_choice = e.ty != Kind::UNIT;
        let (dest, after_join) = dest.deferred(*outgoing);
        let mut pending = match &arms.get(arm).ok_or(Error::Choices)?.body {
            Some(body) => self.arm(body, dest)?,
            None => match dest.destination {
                Destination::Operand => Some(Pending {
                    arm_value: None,
                    input: Input::Constant,
                    row: None,
                }),
                Destination::Caller => None,
                Destination::Temporary(_) | Destination::Local(_, _) => {
                    return Err(Error::MissingResult)
                }
            },
        };
        if let Some(s) = conditional.filter(|_| arm == 0) {
            self.expire(self.f.bindings[s.slot].scope.end);
        }
        if let Some((row, d)) = after {
            self.emit(row, d);
        }
        self.turns[index].end = self.events.len();
        if let Some((row, d)) = joined {
            self.emit(row, d);
        }
        if let Some(p) = &mut pending {
            p.row = Some(e.site.last);
        }
        self.resume(after_join, pending, &e.ty)
    }

    fn unpack(&mut self, plan: &Unpack) -> Check<()> {
        if let Some(pattern) = plan.mention {
            self.mention(plan.subject, pattern)?;
        }
        for binding in &plan.bindings {
            let slot = binding.slot;
            let target = Place::named(slot, self.f.bindings[slot].token);
            let value = self.eval(&binding.input)?;
            self.install(&Target::direct(target), value, binding.input.site)?;
            self.active.push(slot);
        }
        Ok(())
    }
    fn statement(&mut self, statement: &Statement, completed: Site) -> Check<()> {
        match statement {
            Statement::Unpack(plan) => self.unpack(plan)?,
            Statement::Let { slot, value } => {
                let slot = *slot;
                let token = self.f.bindings[slot].token;
                let target = Place::named(slot, token);
                match value {
                    Some(Expr {
                        form: Form::Block(inner),
                        ty,
                        site,
                        ..
                    }) => {
                        self.scope(
                            inner,
                            ty,
                            Delivery::direct(Destination::Local(target, *site)),
                            false,
                        )?;
                    }
                    Some(
                        e @ Expr {
                            form: Form::Choose { .. },
                            ..
                        },
                    ) => {
                        self.branch(
                            e,
                            e.site,
                            Delivery::direct(Destination::Local(target, e.site)),
                        )?;
                    }
                    Some(
                        e @ Expr {
                            form: Form::Arm { .. },
                            ..
                        },
                    ) => {
                        self.arm(e, Delivery::direct(Destination::Local(target, e.site)))?;
                    }
                    Some(e) => {
                        let value = self.eval(e)?;
                        self.install(&Target::direct(target), value, e.site)?;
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
                        self.emit(init.site.last, Inspect { slot, receipt });
                    }
                }
                self.active.push(slot);
            }
            Statement::Evaluate(e) if matches!(e.form, Form::Choose { .. }) => {
                self.branch(e, completed, Delivery::direct(Destination::Operand))?
                    .ok_or(Error::MissingResult)?;
            }
            Statement::Evaluate(e) => {
                let result = self.eval(e)?;
                if let Some(value) = self.borrowed.take() {
                    if e.ty != Kind::UNIT {
                        return Err(Error::Carrier);
                    }
                    self.emit(
                        completed.last,
                        Drop {
                            value,
                            cause: Cause::Discard,
                        },
                    );
                } else if e.ty.marked_result() {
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
                    self.emit(completed.last, end);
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

    fn close(&mut self, base: usize, block: Site, arm: bool, outer: bool, statements: Vec<Site>) {
        let slots = self.active.split_off(base);
        self.depart(slots, block, arm, outer, statements);
    }

    fn expire(&mut self, point: usize) {
        while let Some(&slot) = self.subjects.last() {
            let block = self.f.bindings[slot].scope;
            if block.end > point {
                break;
            }
            self.subjects.pop();
            self.depart(vec![slot], block, true, false, vec![]);
        }
    }

    fn depart(
        &mut self,
        slots: Vec<Slot>,
        block: Site,
        arm: bool,
        outer: bool,
        statements: Vec<Site>,
    ) {
        let end = block.last;
        for &slot in slots.iter().rev() {
            self.destroy(slot, end, Cause::Exit(slot));
            if slot >= self.f.parameters && self.f.bindings[slot].ty.is_mutable_reference() {
                self.emit(end, Retire { slot });
            }
        }
        // Input lifetimes run through Return. Its boundary is
        // after every local storage end and every parameter drop.
        // A direct reference result carries its loan into the caller.
        if outer && !self.f.result.is_reference() {
            for slot in (0..self.f.parameters).rev() {
                let b = &self.f.bindings[slot];
                if b.mutable && b.ty.is_mutable_reference() {
                    self.emit(end, Retire { slot });
                }
            }
        }
        self.closes.push(Close {
            block,
            arm,
            statements,
            slots,
            cut: self.events.len(),
            outer,
        });
    }
    fn scope(
        &mut self,
        body: &Scope,
        ty: &Kind,
        dest: Delivery,
        outer: bool,
    ) -> Check<Option<Pending>> {
        let base = if outer { 0 } else { self.active.len() };
        let mut last = body.block.first;
        let mut previous = None;
        for s in &body.statements {
            self.gap(last, s.site.first, previous);
            previous = Some(s.site);
            self.statement(&s.action, s.complete)?;
            self.expire(s.complete.end);
            last = s.complete.last;
        }
        let end = body.block.last;
        let after = *ty == Kind::UNIT && body.return_end().is_none();
        if let Some(extent) = body.tail_extent() {
            self.gap(last, extent.first, previous);
            last = extent.last;
        }
        // An adjusted block fills a private place. Only the
        // reborrow reaches its destination.
        let (inner, mut after_close) = dest.deferred(body.outgoing);
        let mut pending = if let Some(
            e @ Expr {
                form: Form::Choose { .. } | Form::Arm { .. } | Form::Block(_),
                ..
            },
        ) = &body.tail
        {
            let pending = self.arm(e, inner)?;
            if after {
                self.gap(last, end, None);
            }
            pending
        } else {
            let unit_end = (*ty == Kind::UNIT && !outer).then_some(end);
            let mut result = match &body.tail {
                Some(e) => self.expression(e, unit_end)?,
                None => Pending {
                    arm_value: None,
                    input: Input::Constant,
                    row: None,
                },
            };
            // For a direct unit tail the edit includes a semicolon. It
            // evaluates the tail but intercepts its outward delivery.
            if after {
                self.gap(last, end, None);
            }
            if unit_end.is_some() && result.input == Input::Constant {
                result.row = unit_end;
            }

            self.deliver(result, inner, ty, body.tail.as_ref())?
        };
        self.expire(body.block.end - 1);
        // The final adjustment of a function fills _0 before
        // closing its body. Inner blocks adjust after closing.
        if outer {
            pending = self.resume(after_close.take(), pending, ty)?;
        }
        self.close(
            base,
            body.block,
            false,
            outer,
            body.statements
                .iter()
                .map(|s| s.site)
                .chain(body.tail_extent())
                .collect(),
        );
        // The supplying occurrence keeps its own date. Its consumer
        // cannot run until after the block's last effect.
        if let Some(p) = &mut pending {
            p.row = Some(end);
        }
        self.resume(after_close, pending, ty)
    }
}

fn walk(f: &Function, prefix: Vec<usize>) -> Check<Frame<'_>> {
    let mut frame = Frame {
        f,
        prefix,
        turns: vec![],
        slots: vec![State::Empty; f.bindings.len()],
        fields: f
            .bindings
            .iter()
            .map(|b| vec![State::Empty; b.owned().len()])
            .collect(),
        parts: Parts::default(),
        active: (0..f.parameters).collect(),
        subjects: vec![],
        events: vec![],
        cuts: vec![],
        next_temporary: f.bindings.len(),
        borrowed: None,
        forwarded: Default::default(),
        slices: Default::default(),
        closes: vec![],
    };
    for slot in 0..f.parameters {
        let id = frame.emit(f.bindings[slot].token.first, Enter { slot });
        frame.slots[slot] = State::Full(id);
        frame.fields[slot].fill(State::Full(id));
    }
    frame.scope(
        &f.body,
        &f.result,
        Delivery::direct(Destination::Caller),
        true,
    )?;
    if !frame.subjects.is_empty() {
        return Err(Error::Choices);
    }
    Ok(frame)
}

fn finish(mut frame: Frame<'_>) -> Check<(History, carriers::Hits)> {
    let f = frame.f;
    let (mut shared, hits) = carriers::predict(f, &frame.events, &frame.closes, &frame.parts)?;
    shared.forwarded = frame.forwarded;
    shared.slices = frame.slices;
    carriers::contents(f, &frame.events, &mut shared)?;
    frame.parts.exit = frame
        .fields
        .into_iter()
        .enumerate()
        .filter(|(_, states)| !states.is_empty())
        .collect();
    Ok((
        History {
            parts: frame.parts,
            turns: frame.turns,
            gaps: answer(f, &frame.events, frame.cuts, &shared),
            shared,
            exit: frame.slots,
            closes: frame.closes,
            events: frame.events,
        },
        hits,
    ))
}

// Advance the last choice with an unvisited alternative. No effects
// of the departed sibling become inputs of the new interpretation.
pub(super) fn evaluate(f: &Function) -> Check<Paths<History>> {
    let mut prefix = Vec::new();
    let mut paths = Vec::new();
    let mut frames = vec![];
    loop {
        if frames.len() >= f.ways {
            return Err(Error::Choices);
        }
        let value = walk(f, std::mem::take(&mut prefix))?;
        let via: Vec<_> = value
            .turns
            .iter()
            .map(|t| {
                t.trial.as_ref().map_or(
                    Choice {
                        test: t.fork.test,
                        arm: t.arm,
                        arity: t.fork.arms.len(),
                    },
                    |p| p.choice,
                )
            })
            .collect();
        let next = via.iter().rposition(|c| c.arm + 1 < c.arity);
        if let Some(i) = next {
            prefix = via[..=i].iter().map(|c| c.arm).collect();
            prefix[i] += 1;
        }
        frames.push((via, value));
        if next.is_none() {
            break;
        }
    }
    if frames.len() != f.ways {
        return Err(Error::Choices);
    }
    destruction::settle(f, &mut frames)?;
    let mut obstructions = Vec::new();
    for (via, frame) in frames {
        let (value, hits) = finish(frame)?;
        obstructions.push(hits);
        paths.push(Path { via, value });
    }
    let mut family = Paths::try_from(paths).map_err(|()| Error::Choices)?;
    choices::resolve(f, &mut family, obstructions)?;
    Ok(family)
}

// A proposed edit runs on *all* visits to this exact break. Keep the
// arriving state for its explanation, but give every visit one verdict.
fn meet(paths: &mut Paths<History>) {
    struct Permissions {
        read: bool,
        exclusive: bool,
        take: bool,
        assign: bool,
        through: Option<Through>,
    }
    let mut all = std::collections::BTreeMap::new();
    for path in paths.iter() {
        for gap in &path.value.gaps {
            for (&s, root) in gap.active.iter().zip(&gap.slots) {
                for (i, a) in std::iter::once(root).chain(&root.fields).enumerate() {
                    let p = all.entry((gap.key(), s, i)).or_insert(Permissions {
                        read: true,
                        exclusive: true,
                        take: true,
                        assign: true,
                        through: a.through,
                    });
                    p.read &= a.read;
                    p.exclusive &= a.exclusive;
                    p.take &= a.take.unwrap_or(false);
                    p.assign &= a.assign;
                    if let Some(t) = &mut p.through {
                        let w = a.through.expect("the type of a binding is fixed");
                        t.read &= w.read;
                        t.write &= w.write;
                    }
                }
            }
        }
    }
    for h in paths.values_mut() {
        for gap in &mut h.gaps {
            let key = gap.key();
            for (&s, a) in gap.active.iter().zip(&mut gap.slots) {
                let set = |i: usize, a: &mut Answer| {
                    let p = &all[&(key, s, i)];
                    a.read = p.read;
                    a.exclusive = p.exclusive;
                    a.take = a.take.map(|_| p.take);
                    a.assign = p.assign;
                    a.through = p.through;
                };
                set(0, a);
                for (i, member) in a.fields.iter_mut().enumerate() {
                    set(i + 1, member);
                }
            }
        }
    }
}

// Scan each suffix only as far as the following cut. A write erases
// dependency on the old value. A later drop is never a demand for it.
fn answer(f: &Function, events: &[Event], cuts: Vec<Cut>, shared: &Shared) -> Vec<Gap> {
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
                // No edit can name an intermediate String.
                Borrow { source, .. } if source.slot >= next.len() => {}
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
                // A mention needs the lifetime but does not prevent a take.
                Mention { .. } => {}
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
                | Save { .. }
                | Complete { .. }
                | Call { .. }
                | Return { .. }
                | Unused { .. }
                | Drop { .. } => {}
            }
        }
        end = cut.at;
        let mut meanings = std::collections::BTreeMap::new();
        for &slot in &cut.active {
            meanings.insert(&f.bindings[slot].name, slot);
        }
        let (first, last, inline) = (cut.first, cut.last, cut.inline);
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
                    Loss::Close(owner) => {
                        let scope = f.bindings[owner].scope;
                        match inline {
                            Some(byte) => scope.end <= byte,
                            None => scope.last < first,
                        }
                    }
                });
                let read = visible && matches!(state, State::Full(_)) && invalid.is_none();
                let through = binding
                    .ty
                    .is_mutable_reference()
                    .then_some(Through { read, write: read });
                // Apply outstanding grants to each comparable place in resolve.
                let installed = matches!(state, State::Full(_) | State::Partial(_));
                let indirect = binding.ty.is_reference();
                let writable = binding.fields_mutable();
                let fields = binding
                    .members
                    .iter()
                    .enumerate()
                    .map(|(i, member)| {
                        let child = if indirect { state } else { children[i] };
                        let usable = visible && !binding.members.sum() && member.visible;
                        let read = usable && invalid.is_none() && matches!(child, State::Full(_));
                        Answer {
                            state: child,
                            fields: vec![],
                            hidden_by: (!visible).then_some(current),
                            demands: vec![],
                            invalid,
                            interference: None,
                            read,
                            exclusive: read && writable,
                            through: None,
                            take: member.moves().then_some(
                                !indirect
                                    && read
                                    && binding.drop_owner(i).is_none()
                                    && later[slot][i] != Some(Next::Demand),
                            ),
                            assign: installed
                                && usable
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
                    interference: None,
                    demands: vec![],
                    state,
                    hidden_by: (!visible).then_some(current),
                    read,
                    exclusive: read && binding.mutable,
                    take: binding
                        .ty
                        .moves()
                        .then_some(read && next[slot] != Some(Next::Demand)),
                    assign: visible
                        && (binding.mutable || (state == State::Empty && next[slot].is_none())),
                }
            })
            .collect();
        gaps.push(Gap {
            subjects: Default::default(),
            inline,
            first,
            last,
            cut: cut.at,
            active: cut.active,
            slots,
        });
    }
    gaps.reverse();
    gaps
}
