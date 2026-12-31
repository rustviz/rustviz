//! Interpret only the typed, accepted source. MIR, compiler storage
//! lifetimes and the picture cannot contribute an answer here.
use super::{
    history::{Action::*, *},
    written::{Action as Statement, Expr, Form, Function, Place, Slot},
    Kind,
};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(super) enum Error {
    MissingReceipt(Slot),
    MissingResult,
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

struct Cut {
    first: usize,
    last: usize,
    at: usize,
    states: Vec<State>,
}

struct Frame<'a> {
    f: &'a Function,
    slots: Vec<State>,
    events: Vec<Event>,
    cuts: Vec<Cut>,
}

impl Frame<'_> {
    fn emit(&mut self, row: usize, action: Action) -> Id {
        let id = self.events.len();
        self.events.push(Event { row, action });
        id
    }

    fn gap(&mut self, previous: usize, next: usize) {
        if previous >= next {
            return;
        }
        let mut push = |first, last| {
            if first <= last {
                self.cuts.push(Cut {
                    first,
                    last,
                    at: self.events.len(),
                    states: self.slots.clone(),
                });
            }
        };
        let mut first = previous + 1;
        for &row in self.f.in_comment.range(first..=next) {
            push(first, row - 1);
            first = row + 1;
        }
        push(first, next);
    }

    fn read(&mut self, source: Place) -> Check<Pending> {
        let slot = source.slot;
        let State::Full(receipt) = self.slots[slot] else {
            return Err(Error::MissingReceipt(slot));
        };
        let row = source.token.first;
        let owned = self.f.bindings[slot].ty == Kind::String;
        let mode = if owned { Mode::Move } else { Mode::Copy };
        let id = self.emit(
            row,
            Read {
                source,
                receipt,
                mode,
            },
        );
        if owned {
            self.slots[slot] = State::Moved(id);
        }
        Ok(Pending {
            input: Input::From(id),
            row: Some(row),
        })
    }

    fn destroy(&mut self, slot: Slot, row: usize, cause: Cause) {
        if self.f.bindings[slot].ty == Kind::String {
            if let State::Full(value) = self.slots[slot] {
                self.emit(row, Drop { value, cause });
            }
        }
    }

    // Only called *after* the entire RHS has been evaluated. It may
    // have taken this very value, or replaced it with a different one.
    fn install(&mut self, target: Place, value: Pending) -> usize {
        let slot = target.slot;
        let row = target.token.first.max(value.row.unwrap_or(0));
        self.destroy(slot, row, Cause::Replace(slot));
        let id = self.emit(
            row,
            Write {
                target,
                input: value.input,
            },
        );
        self.slots[slot] = State::Full(id);
        row
    }

    fn eval(&mut self, e: &Expr) -> Check<Pending> {
        match &e.form {
            Form::Literal(_) => Ok(Pending {
                input: Input::Constant,
                row: None,
            }),
            Form::Read(place) => self.read(*place),
            Form::Assign { target, value } => {
                let rhs = self.eval(value)?;
                let row = self.install(*target, rhs);
                Ok(Pending {
                    input: Input::Constant,
                    row: Some(row),
                })
            }
            Form::Call {
                path,
                definition,
                args,
                text,
            } => {
                let mut row = path.first;
                let mut inputs = Vec::new();
                if text.is_some() {
                    inputs.push(Input::Constant);
                }
                for arg in args {
                    let value = self.eval(arg)?;
                    if let Some(last) = value.row {
                        row = last;
                    }
                    inputs.push(value.input);
                }
                let id = self.emit(
                    row,
                    Call {
                        path: *path,
                        definition: definition.clone(),
                        args: inputs,
                        result: e.ty,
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
                let init = value.as_ref().map(|e| self.eval(e)).transpose()?;
                let token = self.f.bindings[slot].token;
                debug_assert_eq!(self.slots.len(), slot);
                self.slots.push(State::Empty);
                if let Some(value) = init {
                    self.install(Place { slot, token }, value);
                } else {
                    self.emit(token.first, Empty { slot });
                }
            }
            Statement::Evaluate(e) => {
                let result = self.eval(e)?;
                if e.ty == Kind::String {
                    let Input::From(value) = result.input else {
                        return Err(Error::MissingResult);
                    };
                    self.emit(
                        last,
                        Drop {
                            value,
                            cause: Cause::Discard,
                        },
                    );
                }
            }
        }
        Ok(())
    }

    fn tail(&mut self, e: &Expr) -> Check<Option<(usize, Input)>> {
        let value = self.eval(e)?;
        let row = match (&e.form, value.row) {
            // No caller transfer for a bare () or the unit left by a
            // store. A named unit still has an actual copy occurrence.
            (Form::Assign { .. } | Form::Literal(_), _) if e.ty == Kind::Unit => return Ok(None),
            (Form::Literal(token), _) => token.first,
            (_, Some(row)) => row,
            (_, None) => return Err(Error::MissingResult),
        };
        Ok(Some((row, value.input)))
    }
}

pub(super) fn evaluate(f: &Function) -> Check<History> {
    let mut frame = Frame {
        f,
        slots: vec![],
        events: vec![],
        cuts: vec![],
    };
    for slot in 0..f.parameters {
        let id = frame.emit(f.bindings[slot].token.first, Enter { slot });
        frame.slots.push(State::Full(id));
    }
    let mut last = f.block.first;
    for s in &f.statements {
        frame.gap(last, s.site.first);
        frame.statement(&s.action, s.site.last)?;
        last = s.site.last;
    }
    let mut result = None;
    if let Some(tail) = &f.tail {
        frame.gap(last, f.terminal.unwrap_or(tail.site).first);
        result = frame.tail(tail)?;
        last = tail.site.last;
    }
    if f.result == Kind::Unit && f.terminal.is_none() {
        // With a unit tail, the edit includes a semicolon after it.
        frame.gap(last, f.block.last);
    }
    // An inserted statement after a unit tail would still evaluate
    // that tail, but it would not pass its value to the caller.
    if let Some((row, input)) = result {
        frame.emit(row, Return { input });
    }
    for slot in (0..frame.slots.len()).rev() {
        frame.destroy(slot, f.block.last, Cause::Exit(slot));
    }
    Ok(History {
        gaps: answer(f, &frame.events, frame.cuts),
        exit: frame.slots,
        events: frame.events,
    })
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
                Read { source, .. } => next[source.slot] = Some(Next::Demand),
                Write { target, .. } => next[target.slot] = Some(Next::Store),
                Enter { .. } | Empty { .. } | Call { .. } | Return { .. } | Drop { .. } => {}
            }
        }
        end = cut.at;
        let slots = cut
            .states
            .into_iter()
            .enumerate()
            .map(|(slot, state)| {
                let binding = &f.bindings[slot];
                let read = matches!(state, State::Full(_));
                Answer {
                    state,
                    read,
                    exclusive: read && binding.mutable,
                    take: (binding.ty == Kind::String)
                        .then_some(read && next[slot] != Some(Next::Demand)),
                    assign: binding.mutable || (state == State::Empty && next[slot].is_none()),
                }
            })
            .collect();
        gaps.push(Gap {
            first: cut.first,
            last: cut.last,
            cut: cut.at,
            slots,
        });
    }
    gaps.reverse();
    gaps
}
