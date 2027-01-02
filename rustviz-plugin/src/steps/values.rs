//! Interpret only the typed, accepted source. MIR, compiler storage
//! lifetimes and the picture cannot contribute an answer here.
use super::{
    history::{Action::*, *},
    paths::{Choice, Path},
    written::{
        Action as Statement, Expr, Form, FormatInput, Function, Ingredient, Outgoing, Place, Scope,
        Slot, Target,
    },
    Kind, Paths, Site,
};
use serde::Serialize;

mod boolean;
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

    fn observe(&mut self, first: usize, last: usize, inline: Option<usize>) {
        self.cuts.push(Cut {
            inline,
            first,
            last,
            at: self.events.len(),
            active: self.active.clone(),
            states: self.active.iter().map(|&slot| self.slots[slot]).collect(),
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
            arm_value: None,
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
    fn install(&mut self, dest: Target, value: Pending, rhs: Site) -> Check<usize> {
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

    fn write(&mut self, dest: Target, row: usize, input: Input, rhs: Site) -> Check<()> {
        let target = dest.place;
        if dest.through {
            let receipt = self.receipt(target.slot)?;
            self.emit(
                row,
                Store {
                    target,
                    receipt,
                    rhs,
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
            let id = self.emit(row, Write { target, input, rhs });
            self.slots[target.slot] = State::Full(id);
        }
        Ok(())
    }

    fn load(
        &mut self,
        source: Place,
        result: Kind,
        row: usize,
        base_end: Option<usize>,
        index: Option<Subscript<Input>>,
    ) -> Check<Id> {
        let receipt = self.receipt(source.slot)?;
        Ok(self.emit(
            row,
            Load {
                source,
                index,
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
        replacing: Option<Target>,
    ) -> Check<Pending> {
        if shape.constructor == Constructor::List && !e.ty.inner_lifetimes().is_empty() {
            self.emit(shape.head.last, PrepareList { head: shape.head });
        }
        let mut ready = Vec::with_capacity(fields.len());
        for item in fields {
            let pending = self.operand(&item.value)?;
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
    fn assign(&mut self, target: Target, e: &Expr, rhs: Site) -> Check<usize> {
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
                if target.through {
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
        if e.arm_result() {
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
            let base = self.temporaries.len();
            inputs.push(self.eval(arg)?.input);
            match operator {
                Operator::Assert => self.finish_temporaries(base, e.site),
                Operator::Both(..) => self.finish_temporaries(base, arg.site),
                _ => (),
            }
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
            input: if self.events[id].action.reference_element().is_some() {
                Input::From(id)
            } else {
                Input::Computed(id)
            },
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
        let right = self.operand(value)?.input;
        let row = value.site.last;
        let left = if target.through {
            self.load(target.place, value.ty.clone(), row, None, None)?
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

    fn lend(&mut self, e: &Expr, access: Access) -> Check<Pending> {
        let entry = self.temporaries.len();
        let (Input::From(value) | Input::Computed(value)) = self.eval(e)?.input else {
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
            arm_value: None,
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
                arm_value: None,
                input: Input::Constant,
                row: None,
            }),
            Form::Read(place) => {
                let mode = if e.ty.moves() { Mode::Move } else { Mode::Copy };
                self.read(*place, mode)
            }
            Form::Share(place) => self.read(*place, Mode::Share),
            // The following Write is the copy through this result.
            Form::Element(call) => self.expression(call, due),
            Form::Load(place, index) => {
                let index = match index {
                    None => None,
                    Some(index) => Some(Subscript {
                        brackets: index.brackets,
                        key: self.operand(&index.key)?.input,
                    }),
                };
                // In *(r) the base is still being supplied until ')'.
                // A surrounding pair in (*r) encloses a finished copy.
                let row = e.ungrouped.last;
                let k = self.load(*place, e.ty.clone(), row, Some(e.ungrouped.end), index)?;
                Ok(Pending {
                    arm_value: None,
                    input: Input::From(k),
                    row: Some(row),
                })
            }
            Form::Lend {
                value,
                access,
                forward,
            } => {
                let pending = self.lend(value, *access)?;
                if let Some(step) = forward {
                    let Input::From(id) = pending.input else {
                        return Err(Error::Carrier);
                    };
                    self.forward(id, *step);
                }
                Ok(pending)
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
                access,
                forward,
            } => {
                let State::Full(receipt) = self.slots[place.slot] else {
                    return Err(Error::MissingReceipt(place.slot));
                };
                let row = place.token.first;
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
                    arm_value: None,
                    input: Input::From(id),
                    row: Some(row),
                })
            }
            Form::Calculate { op, args } => self.compute(e, *op, args),
            Form::Update { target, op, value } => self.update(e, *target, *op, value),
            Form::Build { shape, fields } => self.build(e, shape, fields, None),
            Form::Assign { target, value, rhs } => {
                let row = self.assign(*target, value, *rhs)?;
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
                        FormatInput::Produced(expr)
                            if expr.ty.marked_result()
                                && !matches!(
                                    expr.form,
                                    Form::Calculate {
                                        op: Operator::Literal,
                                        ..
                                    }
                                ) =>
                        {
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
                    arm_value: None,
                    input: Input::From(id),
                    row: Some(row),
                })
            }
            Form::Call {
                forward,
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
                // Inputs are supplied at their own uses. The
                // result waits even for an unmarked final argument.
                let row = due.unwrap_or(e.ungrouped.last);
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
                    inputs.push(value.input);
                }
                if args.iter().any(|a| a.ty.has_lifetimes()) {
                    let call = self.events.len() + 1;
                    self.emit(e.ungrouped.last, Complete { call });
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
                        requires: if e.ty.is_reference() {
                            RequiredInput::all(selected, parameters, |n| {
                                args.get(n).map(|a| a.site)
                            })
                            .ok_or(Error::Carrier)?
                        } else {
                            vec![]
                        },
                        args: inputs,
                        // Keep the type before a private reborrow on
                        // the producing event, even if it weakens.
                        result: match (&e.ty, forward) {
                            (Kind::Shared(target), Some(_)) => Kind::Mutable(target.clone()),
                            _ => e.ty.clone(),
                        },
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
                self.install(Target::direct(target), result, rhs)?;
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
                    .or_else(|| match result.input {
                        Input::From(k) if ty.is_reference() => Some(self.events[k].row),
                        _ => result.row,
                    })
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
            dispatch,
            reversed,
            arms,
            outgoing,
        } = &e.form
        else {
            return Err(Error::Choices);
        };
        let owners = self.temporaries.len();
        let input = match (&test.form, test.ty.marked_result()) {
            (Form::Read(place), true) => self.read(*place, Mode::Discriminant)?,
            (Form::Call { .. }, true) => {
                let result = self.expression(test, Some(test.ungrouped.last))?;
                let Input::From(call) = result.input else {
                    return Err(Error::Choices);
                };
                self.emit(test.ungrouped.last, InspectResult { call });
                result
            }
            _ => self.eval(test)?,
        }
        .input;
        if matches!(arms[0].label, Label::Then | Label::Right(_)) {
            self.finish_temporaries(
                owners,
                if matches!(arms[0].label, Label::Then) {
                    *dispatch
                } else {
                    test.site
                },
            );
        }
        let index = self.turns.len();
        let fixed = self.determined(arms[0].label, test, *reversed, &input);
        let arm = fixed
            .or_else(|| self.prefix.get(index).copied())
            .unwrap_or(0);
        let fork = Fork {
            extent: e.site,
            join: e.ungrouped.last,
            test: *dispatch,
            arms: arms
                .iter()
                .map(|a| Arm {
                    label: a.label,
                    body: a.body.as_ref().map(|b| b.site),
                })
                .collect(),
        };
        self.turns.push(Turn {
            determined: fixed.is_some(),
            fork,
            arm,
            input,
            start: self.events.len(),
            end: 0,
        });
        let selected = arms.get(arm).ok_or(Error::Choices)?;
        if let Label::Right(op) = arms[0].label {
            let right = selected
                .body
                .as_ref()
                .map(|body| self.eval(body))
                .transpose()?;
            if let Some(body) = &selected.body {
                self.finish_temporaries(owners, body.site);
            }
            self.turns[index].end = self.events.len();
            return self.boolean(e, op, right, dest);
        }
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
        // A failed if let leaves the scope of its subject before
        // evaluating the alternative, including all earlier
        // arguments of the call providing the tested enum.
        let success = if matches!(arms[0].label, Label::Let { .. }) {
            Some(arms[0].body.as_ref().ok_or(Error::Choices)?.site)
        } else {
            None
        };
        if let Some(site) = success.filter(|_| arm == 1) {
            self.finish_temporaries(owners, site);
        }
        let inside = self.temporaries.len();
        dest.through_choice = e.ty != Kind::UNIT;
        let (dest, after_join) = dest.deferred(*outgoing);
        let mut pending = match &selected.body {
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
        if let Some(body) = &selected.body {
            // A direct match arm, too, has a destruction scope.
            self.finish_temporaries(inside, body.site);
        }
        if let Some((row, d)) = after {
            self.emit(row, d);
        }
        if let Some(site) = success.filter(|_| arm == 0) {
            self.finish_temporaries(owners, site);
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
                    Some(e) => {
                        let value = self.eval(e)?;
                        self.install(Target::direct(target), value, e.site)?;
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
        let mut previous = None;
        for s in &body.statements {
            self.gap(last, s.site.first, previous);
            previous = Some(s.site);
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
            self.gap(last, extent.first, previous);
            last = extent.last;
        }
        // An adjusted block fills a private place. Only the
        // reborrow reaches its destination.
        let (inner, mut after_close) = dest.deferred(body.outgoing);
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
                self.finish_temporaries(owners, body.tail_extent().unwrap_or(e.site));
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
                if let Some(extent) = body.tail_extent() {
                    self.finish_temporaries(owners, extent);
                }
                self.gap(last, end, None);
            }
            if unit_end.is_some() && result.input == Input::Constant {
                result.row = unit_end;
            }

            self.deliver(result, inner, ty, body.tail.as_ref())?
        };
        if let Some(e) = &body.tail {
            self.finish_temporaries(owners, body.tail_extent().unwrap_or(e.site));
        }
        let slots = self.active.split_off(base);
        let (inputs, locals) = slots.split_at(if outer { self.f.parameters } else { 0 });
        for &slot in locals.iter().rev() {
            self.destroy(slot, end, Cause::Exit(slot));
            if self.f.bindings[slot].ty.is_mutable_reference() {
                self.emit(end, Retire { slot });
            }
        }
        // A function body's final adjustment reborrows its private
        // value into _0 after its locals die, before parameter drops.
        if outer {
            pending = self.resume(after_close.take(), pending, ty)?;
            for &slot in inputs.iter().rev() {
                self.destroy(slot, end, Cause::Exit(slot));
            }
        }
        // Input lifetimes run through Return. Its boundary is
        // after every local storage end and every parameter drop.
        // A direct reference result carries its loan into the caller.
        if outer {
            for slot in (0..self.f.parameters).rev() {
                let b = &self.f.bindings[slot];
                if b.mutable && b.ty.is_reference() {
                    self.emit(end, Retire { slot });
                }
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
        self.resume(after_close, pending, ty)
    }
}

fn walk(f: &Function, prefix: &[usize]) -> Check<(History, carriers::ConflictsAt)> {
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
    let (mut shared, hits) = carriers::predict(f, &frame.events, &frame.closes, frame.forwarded)?;
    shared.slices = frame.slices;
    carriers::contents(f, &frame.events, &mut shared)?;
    Ok((
        History {
            turns: frame.turns,
            gaps: answer(f, &frame.events, frame.cuts),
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
    let mut obstructions = Vec::new();
    loop {
        if paths.len() >= f.ways {
            return Err(Error::Choices);
        }
        let (value, hits) = walk(f, &prefix)?;
        obstructions.push(hits);
        let via: Vec<_> = value
            .turns
            .iter()
            .map(|t| Choice {
                test: t.fork.test,
                arm: t.arm,
                arity: t.fork.arms.len(),
                determined: t.determined,
            })
            .collect();
        let next = via
            .iter()
            .rposition(|c| !c.determined && c.arm + 1 < c.arity);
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
            for (&s, a) in gap.active.iter().zip(&gap.slots) {
                let p = all.entry((gap.key(), s)).or_insert(Permissions {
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
            let key = gap.key();
            for (&s, a) in gap.active.iter().zip(&mut gap.slots) {
                let p = &all[&(key, s)];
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
fn answer(f: &Function, events: &[Event], cuts: Vec<Cut>) -> Vec<Gap> {
    #[derive(Clone, Copy, PartialEq)]
    enum Next {
        Demand,
        Store,
    }
    let mut next = vec![None; f.bindings.len()];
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
                // A mention needs the lifetime but does not prevent a take.
                Mention { .. } => {}
                Inspect { slot, .. } => next[*slot] = Some(Next::Demand),
                Write { target, .. } => {
                    next[target.slot] = Some(Next::Store);
                }
                Enter { .. }
                | Retire { .. }
                | Empty { .. }
                | Lend { .. }
                | PrepareList { .. }
                | InspectResult { .. }
                | EndTemporary { .. }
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
            .zip(cut.states)
            .map(|(&slot, state)| {
                let binding = &f.bindings[slot];
                let current = meanings[&binding.name];
                let visible = current == slot;
                let read = visible && matches!(state, State::Full(_));
                let through = binding
                    .ty
                    .is_mutable_reference()
                    .then_some(Through { read, write: read });
                Answer {
                    through,
                    invalid: None,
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

fn invalidation(
    f: &Function,
    shared: &Shared,
    state: State,
    at: Id,
    first: usize,
    inline: Option<usize>,
) -> Option<Loss> {
    let State::Full(receipt) = state else {
        return None;
    };
    let past = |loss: &Loss| match *loss {
        Loss::Move(k)
        | Loss::Replace(k)
        | Loss::Borrow(k)
        | Loss::Activation(k)
        | Loss::Read(k)
        | Loss::SharedBorrow(k)
        | Loss::Reservation(k)
        | Loss::Update(k) => k < at,
        Loss::Close(owner) => {
            let scope = f.bindings[owner].scope;
            match inline {
                Some(byte) => scope.end <= byte,
                None => scope.last < first,
            }
        }
    };
    shared
        .blocked
        .get(&receipt)
        .filter(|b| b.bridge.map_or_else(|| past(&b.cause), |start| start < at))
        .map(|b| b.cause)
        .or_else(|| {
            shared
                .references
                .get(&receipt)
                .and_then(|r| r.lost)
                .filter(past)
        })
}
