//! Interpret only the typed, accepted source. MIR, compiler storage
//! lifetimes and the picture cannot contribute an answer here.
use super::{
    history::{Action::*, *},
    paths::{Choice, Path},
    written::{
        Action as Statement, Expr, Form, FormatInput, Function, Ingredient, Place, Scope, Slot,
        Target,
    },
    Kind, Paths, Site,
};
use serde::Serialize;

mod carriers;
mod choices;
mod enclosed;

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
    input: Input,
    // Some effects produce unit without carrying a value from a
    // previous event. Their row still constrains the enclosing store.
    row: Option<usize>,
}

#[derive(Clone, Copy)]
enum Destination {
    Local(Place),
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

impl Delivery {
    fn direct(destination: Destination) -> Self {
        Self {
            destination,
            through_choice: false,
        }
    }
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
}

struct Frame<'a> {
    f: &'a Function,
    prefix: &'a [usize],
    turns: Vec<Turn>,
    slots: Vec<State>,
    active: Vec<Slot>,
    closes: Vec<Close>,
    events: Vec<Event>,
    forwarded: std::collections::BTreeMap<Id, Vec<Forward>>,
    cuts: Vec<Cut>,
    temporaries: Vec<(Id, bool)>,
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

    fn observe(&mut self, why: Observation) {
        self.cuts.push(Cut {
            why,
            at: self.events.len(),
            active: self.active.clone(),
            states: self.active.iter().map(|&slot| self.slots[slot]).collect(),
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

    fn read(&mut self, source: Place, mode: Mode) -> Check<Pending> {
        let slot = source.slot;
        let State::Full(receipt) = self.slots[slot] else {
            return Err(Error::MissingReceipt(slot));
        };
        let row = source.token.first;
        let moved = mode == Mode::Move;
        let id = self.emit(
            row,
            Read {
                source,
                receipt,
                mode,
            },
        );
        if moved {
            self.slots[slot] = State::Moved(id);
        }
        Ok(Pending {
            input: Input::From(id),
            row: Some(row),
        })
    }

    fn destroy(&mut self, slot: Slot, row: usize, cause: Cause) {
        if self.f.bindings[slot].ty.needs_drop() {
            if let State::Full(value) = self.slots[slot] {
                self.emit(row, Drop { value, cause });
            }
        }
    }

    fn receipt(&self, slot: Slot) -> Check<Id> {
        match self.slots[slot] {
            State::Full(id) => Ok(id),
            _ => Err(Error::MissingReceipt(slot)),
        }
    }

    // Evaluate the entire RHS first. It may have taken the named
    // value or changed what a still initialized pointer points at.
    fn install(&mut self, dest: Target, value: Pending) -> Check<usize> {
        let row = dest.place.token.first.max(value.row.unwrap_or(0));
        self.before_store(dest, row)?;
        self.write(dest, row, value.input)?;
        Ok(row)
    }

    fn before_store(&mut self, dest: Target, row: usize) -> Check<()> {
        let target = dest.place;
        if dest.through {
            let Kind::Mutable(t) = &self.f.bindings[target.slot].ty else {
                return Err(Error::Carrier);
            };
            if Kind::Value(t.clone()).needs_drop() {
                let receipt = self.receipt(target.slot)?;
                self.emit(row, DropThrough { target, receipt });
            }
        } else {
            self.destroy(target.slot, row, Cause::Replace(target.slot));
        }
        Ok(())
    }

    fn write(&mut self, dest: Target, row: usize, input: Input) -> Check<()> {
        let target = dest.place;
        if dest.through {
            let receipt = self.receipt(target.slot)?;
            self.emit(
                row,
                Store {
                    target,
                    receipt,
                    input,
                },
            );
        } else {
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
        }
        Ok(())
    }

    fn load(&mut self, source: Place, result: Kind, row: usize, implicit: bool) -> Check<Id> {
        let receipt = self.receipt(source.slot)?;
        Ok(self.emit(
            row,
            Load {
                source,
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
        replacing: Option<Target>,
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
    fn assign(&mut self, target: Target, e: &Expr) -> Check<usize> {
        if let Form::Build { shape, fields } = &e.form {
            if shape.constructor == Constructor::Tuple {
                let value = self.build(e, shape, fields, Some(target))?;
                self.write(target, e.ungrouped.last, value.input)?;
                return Ok(e.ungrouped.last);
            }
        }
        if let Form::Choose { .. } = &e.form {
            if e.ty.is_reference() {
                // An empty holder, an address last in each arm and
                // no intervening event or break. As for a coerced
                // initializer, one delivery covers the whole chain.
                if target.through
                    || self.slots[target.place.slot] != State::Empty
                    || self
                        .branch(
                            e,
                            e.site,
                            Delivery::direct(Destination::Local(target.place)),
                        )?
                        .is_some()
                {
                    return Err(Error::MissingResult);
                }
                let State::Full(id) = self.slots[target.place.slot] else {
                    return Err(Error::MissingResult);
                };
                return Ok(self.events[id].row);
            }
        }
        let rhs = self.operand(e)?;
        self.install(target, rhs)
    }

    // An immediate choice fills the operand before closing the arm.
    // Its consumer can be an assignment or a later call.
    fn operand(&mut self, e: &Expr) -> Check<Pending> {
        if let Form::Choose { .. } = &e.form {
            self.branch(e, e.site, Delivery::direct(Destination::Temporary(e.site)))?
                .ok_or(Error::MissingResult)
        } else {
            self.eval(e)
        }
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
        target: Target,
        operator: Operator,
        value: &Expr,
    ) -> Check<Pending> {
        // A builtin compound assignment evaluates its right operand
        // before reading the current value of the target.
        let (right, row) = self.argument(value)?;
        let left = if target.through {
            self.load(target.place, value.ty.clone(), row, true)?
        } else {
            let receipt = self.receipt(target.place.slot)?;
            self.emit(
                row,
                Read {
                    source: target.place,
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

    fn lend(&mut self, e: &Expr, access: Access) -> Check<Pending> {
        let entry = self.temporaries.len();
        let Input::From(value) = self.eval(e)?.input else {
            return Err(Error::MissingResult);
        };
        // Storage death is scheduled on entry. Only a completed
        // value can schedule its destructor on top of inner ends.
        if e.ty.needs_drop() {
            self.temporaries.push((value, true));
        } else {
            self.temporaries.insert(entry, (value, false));
        }
        let id = self.emit(
            e.site.last,
            Lend {
                value,
                site: e.site,
                access,
            },
        );
        Ok(Pending {
            input: Input::From(id),
            row: Some(e.site.last),
        })
    }

    fn finish_temporaries(&mut self, base: usize, site: super::file::Site) {
        while self.temporaries.len() > base {
            let (value, dropped) = self.temporaries.pop().unwrap();
            self.emit(
                site.last,
                EndTemporary {
                    value,
                    dropped,
                    end: site.end,
                },
            );
        }
    }

    fn eval(&mut self, e: &Expr) -> Check<Pending> {
        self.expression(e, None)
    }

    // A call can supply anonymous unit at a closing brace or
    // a temporary at a variant test. No operand inherits that date.
    fn expression(&mut self, e: &Expr, due: Option<usize>) -> Check<Pending> {
        match &e.form {
            Form::Choose { .. } | Form::Mention { .. } | Form::Block(_) => self
                .arm(e, Delivery::direct(Destination::Operand))?
                .ok_or(Error::MissingResult),
            Form::Literal(_) => Ok(Pending {
                input: Input::Constant,
                row: None,
            }),
            Form::Read(place) => {
                let mode = if e.ty.moves() { Mode::Move } else { Mode::Copy };
                self.read(*place, mode)
            }
            Form::Lend {
                value,
                access,
                forward,
            } => {
                let pending = self.lend(value, *access)?;
                if let Some(step) = forward {
                    let Input::From(id) = pending.input else {
                        return Err(Error::MissingResult);
                    };
                    self.forward(id, *step);
                }
                Ok(pending)
            }
            Form::Share(place) => self.read(*place, Mode::Share),
            // The following Write is the copy through this result.
            Form::Element(call) => self.expression(call, due),
            Form::Load(place) => {
                // In *(r) the base is still being supplied until ')'.
                // A surrounding pair in (*r) encloses a finished copy.
                let row = e.ungrouped.last;
                let k = self.load(*place, e.ty.clone(), row, false)?;
                Ok(Pending {
                    input: Input::From(k),
                    row: Some(row),
                })
            }
            Form::FieldAddress { source, field } => self.read(*source, Mode::Field(field.clone())),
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
                        source: Place {
                            slot: self.next_temporary,
                            token: e.site,
                        },
                        receipt,
                        access: Access::SHARED,
                    },
                );
                Ok(Pending {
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
                access,
                forward,
            } => {
                let State::Full(receipt) = self.slots[place.slot] else {
                    return Err(Error::MissingReceipt(place.slot));
                };
                let row = place.token.first;
                if access.kind == BorrowKind::Reserved {
                    self.observe(Observation::Reservation(place.slot));
                }
                let id = self.emit(
                    row,
                    Borrow {
                        source: *place,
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
            Form::Update { target, op, value } => self.update(e, *target, *op, value),
            Form::Build { shape, fields } => self.build(e, shape, fields, None),
            Form::Assign { target, value } => {
                let row = self.assign(*target, value)?;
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
                let base = self.temporaries.len();
                for (arg, row) in FormatInput::scheduled(args, finish) {
                    let input = match arg {
                        FormatInput::Variable(source) => {
                            let receipt = self.receipt(source.slot)?;
                            Input::From(self.emit(
                                row,
                                Borrow {
                                    source: *source,
                                    receipt,
                                    access: Access::SHARED,
                                },
                            ))
                        }
                        FormatInput::Produced(expr) if expr.ty.marked_result() => {
                            self.lend(expr, Access::SHARED)?.input
                        }
                        FormatInput::Produced(expr) => self.eval(expr)?.input,
                    };
                    inputs.push(input);
                }
                if !args.is_empty() {
                    self.emit(
                        finish,
                        Complete {
                            call: self.events.len() + 1 + self.temporaries.len() - base,
                        },
                    );
                }
                self.finish_temporaries(base, e.ungrouped);
                let row = due.unwrap_or(finish);
                let id = self.emit(
                    row,
                    Call {
                        path: *path,
                        definition: definition.clone(),
                        parameters: vec![],
                        views: Default::default(),
                        args: inputs,
                        result: e.ty.clone(),
                        format: Some(format.clone()),
                        slice_of: None,
                        range: None,
                        requires: vec![],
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
                parameters,
                views,
                args,
                selected,
                slice_of,
                range,
                text,
            } => {
                let mut row = due.unwrap_or(path.first);
                let mut inputs = Vec::new();
                if text.is_some() {
                    inputs.push(Input::Constant);
                }
                for (i, arg) in args.iter().enumerate() {
                    let value = self.operand(arg)?;
                    if views.get(&i) == Some(&super::history::View::MutableSlice) {
                        let Input::From(id) = value.input else {
                            return Err(Error::MissingResult);
                        };
                        self.forward(
                            id,
                            super::written::Forwarding {
                                kind: BorrowKind::Reserved,
                                storage: None,
                            },
                        );
                    }
                    if let Some(last) = value.row {
                        row = row.max(last);
                    }
                    inputs.push(value.input);
                }
                if args.iter().any(|a| a.ty.has_lifetimes()) {
                    let call = self.events.len() + 1;
                    self.emit(e.ungrouped.last, Complete { call });
                    row = row.max(e.ungrouped.last);
                }
                let id = self.emit(
                    row,
                    Call {
                        path: *path,
                        definition: definition.clone(),
                        parameters: parameters.clone(),
                        views: views.clone(),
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
        let receipt = match dest.destination {
            Destination::Operand => return Ok(Some(result)),
            Destination::Temporary(choice) => {
                let row = result.row.ok_or(Error::MissingResult)?;
                let value = self.emit(
                    row,
                    Save {
                        choice,
                        input: result.input,
                        result: ty.clone(),
                    },
                );
                self.events[value].arm_value = Some(leaf.ok_or(Error::MissingResult)?.site);
                return Ok(Some(Pending {
                    input: Input::From(value),
                    row: Some(row),
                }));
            }
            Destination::Local(target) => {
                self.install(Target::direct(target), result)?;
                let State::Full(id) = self.slots[target.slot] else {
                    return Err(Error::MissingResult);
                };
                id
            }
            Destination::Caller => {
                if *ty == Kind::UNIT && result.input == Input::Constant {
                    return Ok(None);
                }
                let row = result.row.ok_or(Error::MissingResult)?;
                self.emit(
                    row,
                    Return {
                        input: result.input,
                    },
                )
            }
        };
        if dest.through_choice {
            self.events[receipt].arm_value = Some(leaf.ok_or(Error::MissingResult)?.site);
        }
        Ok(None)
    }

    /// Evaluate an arm or a block tail in the caller's destination.
    /// A lone wildcard enters its body on this very path. Even a
    /// place with no current receipt is a valid subject.
    fn arm(&mut self, e: &Expr, dest: Delivery) -> Check<Option<Pending>> {
        match &e.form {
            Form::Block(b) => self.scope(b, &e.ty, dest, false),
            Form::Choose { .. } => self.branch(e, e.site, dest),
            Form::Mention {
                source,
                pattern,
                body,
            } => {
                let slot = source.slot;
                let (receipt, former) = match self.slots[slot] {
                    State::Full(id) => (Some(id), None),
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
                        source: *source,
                        pattern: *pattern,
                        receipt,
                        former,
                    },
                );
                self.arm(body, dest)
            }
            _ => {
                let value = self.eval(e)?;
                self.deliver(value, dest, &e.ty, Some(e))
            }
        }
    }

    fn branch(&mut self, e: &Expr, completed: Site, mut dest: Delivery) -> Check<Option<Pending>> {
        let Form::Choose {
            test,
            negated,
            arms,
        } = &e.form
        else {
            return Err(Error::Choices);
        };
        let input = match (&test.form, test.ty.marked_result()) {
            (Form::Read(place), true) => self.read(*place, Mode::Discriminant)?,
            (Form::Call { .. }, true) => self.expression(test, Some(test.ungrouped.last))?,
            _ => self.eval(test)?,
        }
        .input;
        let index = self.turns.len();
        let arm = self.prefix.get(index).copied().unwrap_or(0);
        let fork = Fork {
            extent: e.site,
            join: e.ungrouped.last,
            test: negated.unwrap_or(test.site),
            arms: arms
                .iter()
                .map(|a| Arm {
                    label: a.label,
                    body: a.body.as_ref().map(|b| b.site),
                })
                .collect(),
        };
        self.turns.push(Turn {
            fork,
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
        if let Some((row, d)) = before {
            self.emit(row, d);
        }
        dest.through_choice = e.ty != Kind::UNIT;
        let mut pending = match &arms.get(arm).ok_or(Error::Choices)?.body {
            Some(body) => self.arm(body, dest)?,
            None => match dest.destination {
                Destination::Operand => Some(Pending {
                    input: Input::Constant,
                    row: None,
                }),
                Destination::Caller => None,
                Destination::Temporary(_) | Destination::Local(_) => {
                    return Err(Error::MissingResult)
                }
            },
        };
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
        Ok(pending)
    }

    fn statement(&mut self, statement: &Statement, completed: Site) -> Check<Option<Id>> {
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
                        self.scope(
                            inner,
                            ty,
                            Delivery::direct(Destination::Local(target)),
                            false,
                        )?;
                    }
                    Some(
                        e @ Expr {
                            form: Form::Choose { .. },
                            ..
                        },
                    ) => {
                        self.branch(e, e.site, Delivery::direct(Destination::Local(target)))?;
                    }
                    Some(e) => {
                        let value = self.eval(e)?;
                        self.install(Target::direct(target), value)?;
                    }
                    None => {
                        self.emit(token.first, Empty { slot });
                    }
                }
                if self.f.bindings[slot].ty.has_lifetimes() {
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
                    if !e.ty.needs_drop() {
                        return Ok(Some(value));
                    }
                    self.emit(
                        completed.last,
                        Drop {
                            value,
                            cause: Cause::Discard,
                        },
                    );
                }
            }
        }
        Ok(None)
    }

    fn forward(&mut self, id: Id, step: super::written::Forwarding) {
        self.forwarded.entry(id).or_default().push(Forward {
            kind: step.kind,
            storage: step.storage,
            cut: self.events.len(),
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
        for s in &body.statements {
            self.gap(last, s.site.first);
            let owners = self.temporaries.len();
            let unused = self.statement(&s.action, s.complete)?;
            self.finish_temporaries(owners, s.complete);
            if let Some(value) = unused {
                self.emit(s.complete.last, Unused { value });
            }
            last = s.complete.last;
        }
        let end = body.block.last;
        let after = *ty == Kind::UNIT && body.return_end().is_none();
        if let Some(extent) = body.tail_extent() {
            self.gap(last, extent.first);
            last = extent.last;
        }
        // An adjusted block fills a private place. Only the reborrow
        // reaches the destination. Other block tails and all choices
        // inherit the destination and deliver before closing the arm.
        let (inner, after_close) = match body.outgoing {
            Some(_) if outer => (dest, None),
            Some(step) => (Delivery::direct(Destination::Operand), Some((dest, step))),
            None => (dest, None),
        };
        let owners = self.temporaries.len();
        let mut pending = if let Some(
            e @ Expr {
                form: Form::Choose { .. } | Form::Mention { .. } | Form::Block(_),
                ..
            },
        ) = &body.tail
        {
            let pending = self.arm(e, inner)?;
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
                if let Some(extent) = body.tail_extent() {
                    self.finish_temporaries(owners, extent);
                }
                self.gap(last, end);
            }
            if unit_end.is_some() && result.input == Input::Constant {
                result.row = unit_end;
            }
            if let (true, Some(step)) = (outer, body.outgoing) {
                let Input::From(operand) = result.input else {
                    return Err(Error::Carrier);
                };
                self.forward(operand, step);
            }
            self.deliver(result, inner, ty, body.tail.as_ref())?
        };
        if let Some(extent) = body.tail_extent() {
            self.finish_temporaries(owners, extent);
        }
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
        if let Some((dest, step)) = after_close {
            let value = pending.ok_or(Error::MissingResult)?;
            let Input::From(operand) = value.input else {
                return Err(Error::Carrier);
            };
            self.forward(operand, step);
            return self.deliver(value, dest, ty, body.tail.as_ref());
        }
        Ok(pending)
    }
}

fn walk(f: &Function, prefix: &[usize]) -> Check<History> {
    let mut frame = Frame {
        f,
        prefix,
        turns: vec![],
        slots: vec![State::Empty; f.bindings.len()],
        active: (0..f.parameters).collect(),
        events: vec![],
        cuts: vec![],
        temporaries: vec![],
        next_temporary: f.bindings.len(),
        borrowed: None,
        forwarded: Default::default(),
        slices: Default::default(),
        closes: vec![],
    };
    for slot in 0..f.parameters {
        let id = frame.emit(f.bindings[slot].token.first, Enter { slot });
        frame.slots[slot] = State::Full(id);
    }
    frame.scope(
        &f.body,
        &f.result,
        Delivery::direct(Destination::Caller),
        true,
    )?;
    let mut shared = carriers::predict(f, &frame.events, &frame.closes, frame.forwarded)?;
    shared.slices = frame.slices;
    carriers::contents(f, &frame.events, &mut shared)?;
    Ok(History {
        turns: frame.turns,
        gaps: answer(f, &frame.events, frame.cuts, &mut shared)?,
        shared,
        exit: frame.slots,
        closes: frame.closes,
        events: frame.events,
    })
}

// Advance the last choice with an unvisited alternative. No effects
// of the departed sibling become inputs of the new interpretation.
pub(super) fn evaluate(f: &Function) -> Check<Paths<History>> {
    if f.ways == 1 {
        return walk(f, &[]).map(Paths::straight);
    }
    let mut prefix = Vec::new();
    let mut paths = Vec::new();
    loop {
        if paths.len() >= f.ways {
            return Err(Error::Choices);
        }
        let value = walk(f, &prefix)?;
        let via: Vec<_> = value
            .turns
            .iter()
            .map(|t| Choice {
                test: t.fork.test,
                arm: t.arm,
                arity: t.fork.arms.len(),
            })
            .collect();
        let next = via.iter().rposition(|c| c.arm + 1 < c.arity);
        if let Some(i) = next {
            prefix = via[..=i].iter().map(|c| c.arm).collect();
            prefix[i] += 1;
        }
        paths.push(Path { via, value });
        if next.is_none() {
            break;
        }
    }
    if paths.len() != f.ways {
        return Err(Error::Choices);
    }
    let mut family = Paths::try_from(paths).map_err(|()| Error::Choices)?;
    choices::resolve(&mut family)?;
    meet(&mut family);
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
            for (&s, a) in gap.active.iter().zip(&gap.slots) {
                let p = all.entry((gap.first, gap.last, s)).or_insert(Permissions {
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
    for h in paths.values_mut() {
        for gap in &mut h.gaps {
            for (&s, a) in gap.active.iter().zip(&mut gap.slots) {
                let p = &all[&(gap.first, gap.last, s)];
                a.read = p.read;
                a.exclusive = p.exclusive;
                a.take = a.take.map(|_| p.take);
                a.assign = p.assign;
                a.through = p.through;
            }
        }
    }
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
    let mut mentioned = vec![None; f.bindings.len()];
    let mut end = events.len();
    let mut gaps = Vec::with_capacity(cuts.len());
    for cut in cuts.into_iter().rev() {
        for event in events[cut.at..end].iter().rev() {
            match &event.action {
                // No edit can name an intermediate String.
                Borrow { source, .. } if source.slot >= next.len() => {}
                Read { source, .. }
                | Borrow { source, .. }
                | Load { source, .. }
                | Store { target: source, .. }
                | DropThrough { target: source, .. } => next[source.slot] = Some(Next::Demand),
                // A mention keeps the lifetime even after a move.
                // It never prevents a take in its own right.
                Mention {
                    source,
                    receipt,
                    former,
                    ..
                } => {
                    mentioned[source.slot] = receipt.or(*former);
                }
                Inspect { slot, .. } => next[*slot] = Some(Next::Demand),
                Write { target, .. } => {
                    next[target.slot] = Some(Next::Store);
                    mentioned[target.slot] = None;
                }
                Enter { .. }
                | Retire { .. }
                | Empty { .. }
                | Compute { .. }
                | Build { .. }
                | Save { .. }
                | Complete { .. }
                | Lend { .. }
                | EndTemporary { .. }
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
            let receipt = match state {
                State::Full(k) if next[slot] == Some(Next::Demand) => k,
                _ => match mentioned[slot] {
                    Some(k) => k,
                    None => continue,
                },
            };
            if let Some(r) = shared.references.get(&receipt) {
                for k in shared.required(&r.origin) {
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
        for (&operand, saved) in &shared.arguments {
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
        for (&start, held) in &shared.enclosed {
            if start >= cut.at || held.last < cut.at {
                continue;
            }
            for &issue in &held.issues {
                let owner = shared.loans[&issue].owner;
                if issue < cut.at
                    && shared
                        .ends
                        .iter()
                        .any(|e| e.issue == issue && e.last().is_some_and(|u| u.after >= cut.at))
                    && cut.active.binary_search(&owner).is_ok()
                {
                    waiting
                        .entry(owner)
                        .or_default()
                        .push(Demand { issue, by: held.by });
                }
            }
        }
        if !shared.enclosed.is_empty() {
            for list in waiting.values_mut() {
                list.sort_by_key(|d| (d.by, d.issue));
                list.dedup();
            }
        }
        // Ask the same question just before the receiver is
        // evaluated, even on one line with no editable break.
        let (first, last) = match cut.why {
            Observation::Break { first, last } => (first, last),
            Observation::Reservation(owner) => {
                if let Some(readers) = waiting.remove(&owner) {
                    let mut receipts = Vec::new();
                    for d in readers {
                        // An older pending argument would need this
                        // place through the activation, which conflicts.
                        let Holder::Named { receipt, .. } = d.by else {
                            return Err(Error::Carrier);
                        };
                        let direct = shared
                            .references
                            .get(&receipt)
                            .is_some_and(|r| shared.required(&r.origin).any(|k| k == d.issue));
                        let inside = shared
                            .enclosed
                            .get(&receipt)
                            .is_some_and(|v| v.by == d.by && v.issues.contains(&d.issue));
                        if !(direct || inside)
                            || !matches!(events[d.issue].action,Borrow{access,..}
                                if access.kind==BorrowKind::Shared)
                        {
                            return Err(Error::Carrier);
                        }
                        // Consecutive demands from the same name may
                        // require several loans of this receiver.
                        if receipts.last() != Some(&receipt) {
                            receipts.push(receipt);
                        }
                    }
                    shared.at_reservation.insert(cut.at, receipts);
                }
                continue;
            }
        };
        let slots = cut
            .active
            .iter()
            .zip(cut.states)
            .map(|(&slot, state)| {
                let binding = &f.bindings[slot];
                let current = meanings[&binding.name];
                let visible = current == slot;
                let past = |loss: &Loss| match *loss {
                    Loss::Move(k)
                    | Loss::Replace(k)
                    | Loss::Borrow(k)
                    | Loss::Activation(k)
                    | Loss::Read(k)
                    | Loss::SharedBorrow(k)
                    | Loss::Reservation(k)
                    | Loss::Update(k) => k < cut.at,
                    Loss::Close(owner) => f.bindings[owner].scope.last < first,
                };
                let invalid = match state {
                    State::Full(receipt) => shared
                        .blocked
                        .get(&receipt)
                        .filter(|b| b.bridge.map_or_else(|| past(&b.cause), |at| at < cut.at))
                        .map(|b| b.cause)
                        .or_else(|| {
                            shared
                                .references
                                .get(&receipt)
                                .and_then(|r| r.lost)
                                .filter(past)
                        }),
                    _ => None,
                };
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
                Answer {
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
