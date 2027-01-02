//! Reconstruct the history from the compiler's actual operands,
//! ordinary successors and elaborated drops. The proposed events
//! enter only in compare(). No calls into the source interpreter.
mod boolean;
mod calculated;
pub(super) use calculated::earlier_reads;
mod construction;
mod control;
mod elements;
mod loans;
mod outline;
mod parameters;
mod places;
mod promoted;
mod questions;
mod runtime;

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
pub(super) use loans::pointers::{Instructions, Source};
pub(super) use loans::sources;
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
    #[serde(skip)]
    pub(super) index: Option<rustc_hir::def_id::DefId>,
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
    /// Assertion, switched operand and the successful Boolean at
    /// switches which can instead lead to the panic routine.
    #[serde(skip)]
    pub(super) checks: Vec<(Site, Site, bool)>,
    /// The independent listing reader pairs each constant body with
    /// a written expression before accounting for its inner operations.
    #[serde(skip)]
    pub(super) addresses: Vec<(Site, Vec<super::arithmetic::promoted::Calculation>)>,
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

// The string token may start below the opening parenthesis.
// Keep the entire value for construction, and its own row.
enum Immediate {
    Ground(Constant),
    String {
        site: Site,
        text: String,
        row: usize,
    },
}

struct Value {
    input: Input,
    row: Option<usize>,
    // Preserve the actual immediate, including across a tail block.
    constant: Option<Immediate>,
}

struct Installation {
    turn: usize,
    target: Target,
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
    booleans: boolean::Results,
    // A dormant Boolean or unit may be initialized before
    // destruction, while the fresh name is still inaccessible.
    early_writes: BTreeMap<Id, usize>,
    open: Vec<usize>,
    slices: std::collections::BTreeMap<usize, Id>,
    /// Number of completed MIR operations at each event.
    points: Vec<usize>,
    pending_array: Option<(mir::Location, usize, Vec<Option<Value>>)>,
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
    /// Each generated address supplies one tuple position. Save
    /// the event here even when later arguments make more events.
    format_inputs: BTreeMap<mir::Local, Input>,
    /// A format result is delivered after argument storage ends.
    format_result: Option<(usize, usize, Option<Id>, Action)>,
    /// A generated range lasts until the Index call in this block.
    range: Option<(Local, Vec<Value>)>,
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
                if let Some(value) = self.constant_address(c)? {
                    return Ok(value);
                }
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
            let (source, base, index) = if let [mir::PlaceElem::Deref, mir::PlaceElem::Index(key)] =
                p.projection.as_ref()
            {
                let access = self.path.last().ok_or(Error::Operand)?;
                if !self
                    .program
                    .arithmetic
                    .bounds
                    .access
                    .get(access)
                    .is_some_and(|a| a.base == local && a.key == *key)
                {
                    return Err(Error::Operand);
                }
                let (source, brackets) =
                    self.outline.indexed.remove(&outer).ok_or(Error::Operand)?;
                let v = self.scratch[key.index()].take().ok_or(Error::Operand)?;
                (
                    source,
                    brackets,
                    Some(Subscript {
                        brackets,
                        key: v.input,
                    }),
                )
            } else {
                let mut reads = self.outline.loads.range(outer.start..outer.end);
                let (&at, &(source, base)) = reads.next().ok_or(Error::Operand)?;
                if reads.next().is_some() || source.token.end > outer.end {
                    return Err(Error::Operand);
                }
                self.outline.loads.remove(&at);
                (source, base, None)
            };
            if self.outline.named(local) != Some(source.slot) || result.moves() {
                return Err(Error::Operand);
            }
            let row = base.last;
            let receipt = self.named[source.slot].ok_or(Error::Ownership)?;
            let id = self.record(
                if index.is_some() {
                    base.end
                } else {
                    source.token.end
                },
                row,
                Load {
                    source,
                    index,
                    receipt,
                    result,
                    implicit: false,
                    base_end: base.end,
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

    // Link the selected terminal expression to the actual operand
    // of this store, including when two literals share a line. Only
    // the statement skeleton supplies the region of the arm.
    fn supplier(&self, leaf: Option<Site>, value: &Value) -> Check<Option<Site>> {
        let Some(leaf) = leaf else { return Ok(None) };
        let at = match value.input {
            Input::Constant => match value.constant.as_ref() {
                Some(Immediate::Ground(c)) => c.site,
                Some(Immediate::String { site, .. }) => *site,
                None => return Err(Error::Operand),
            },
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
                Compute { site, .. }
                    if site == leaf && self.events[i].action.reference_element().is_some() =>
                {
                    site
                }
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
            .turns
            .iter()
            .position(|t| t.fork.extent == stage.choice)
            .ok_or(Error::Choices)?;
        let leaf = self
            .supplier(stage.supply.arm_value, &value)?
            .ok_or(Error::Operand)?;
        let result = lowered::classify(self.tcx, self.file, self.body.local_decls[dst].ty, span)
            .map_err(|_| Error::Operand)?;
        if (result.is_reference() && !matches!(stage.receiver, outline::Receiver::Argument { .. }))
            || result == Kind::Value(Ground::Unit)
            || self.install.is_some()
        {
            return Err(Error::Destination);
        }
        // As for a binding, the outermost adjustment determines the
        // last transfer. A block inside an arm can delay the save
        // without moving it to the common continuation.
        self.delivery(dst, &stage.supply.transfers, &value.input)?;
        let delay = stage.supply.delay();
        let common = delay == Some(stage.choice);
        if common == self.open.contains(&turn) {
            return Err(Error::Choices);
        }
        if common {
            let t = &self.turns[turn];
            if t.end != self.events.len()
                || site(self.file, span)? != stage.choice
                || !match value.input {
                    Input::From(i) => t.start <= i && i < t.end,
                    // supplier checked the actual literal against this leaf.
                    Input::Constant => match &value.constant {
                        Some(Immediate::String { .. }) => result == Kind::STR,
                        Some(Immediate::Ground(Constant {
                            value: Literal::Address(ty),
                            ..
                        })) => result == *ty,
                        _ => false,
                    },
                    Input::Computed(_) => false,
                }
            {
                return Err(Error::Choices);
            }
        }
        let point = stage.supply.point;
        let row = match (value.input == Input::Constant, &value.constant, delay) {
            (true, Some(Immediate::String { row, .. }), _) => *row,
            (_, _, Some(extent)) => extent.last,
            (true, _, None) => token(self.file, span, false)?.first,
            (false, _, None) => value.row.ok_or(Error::Operand)?,
        };
        let saved = self.record(
            point,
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
            outline::Receiver::Assignment(target) => {
                self.install = Some(Installation {
                    turn,
                    target,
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
        })
    }

    fn receive(&mut self, p: mir::Place<'tcx>, value: Value, span: Span) -> Check<()> {
        let dst = p.local;
        let through = !p.projection.is_empty();
        let ty = lowered::place_type(self.body, p, true).ok_or(Error::Destination)?;
        if dst == mir::RETURN_PLACE {
            let row = match value.row {
                _ if self.body.return_ty().is_unit() && value.input == Input::Constant => {
                    return Ok(())
                }
                Some(row) => row,
                // The final reborrow can span the whole choice.
                // The string literal retains its own token.
                None => match &value.constant {
                    Some(Immediate::String { row, .. }) => *row,
                    _ => token(self.file, span, false)?.first,
                },
            };
            if value.input == Input::Constant {
                let operand = match value.constant.as_ref() {
                    Some(Immediate::Ground(c))
                        if matches!(c.value, Literal::Scalar { .. } | Literal::Address(_)) =>
                    {
                        c.site
                    }
                    Some(Immediate::String { site, .. }) if self.body.return_ty().is_ref() => *site,
                    _ => return Err(Error::Operand),
                };
                if self.literal.replace(operand).is_some() {
                    return Err(Error::Operand);
                }
            }
            let tail = self.outline.tail.take().ok_or(Error::Scope)?;
            // Follow the selected producer. A unit tail can have an
            // insertion before delivery to the caller.
            let leaf = self.supplier(tail.arm_value, &value)?;
            self.delivery(dst, &tail.transfers, &value.input)?;
            let id = self.record(tail.point, row, Return { input: value.input });
            self.events[id].arm_value = leaf;
        } else if let Some(slot) = self.outline.named(dst) {
            let store = self.outline.stores.pop_front().ok_or(Error::Destination)?;
            let target = store.target.place;
            if target.slot != slot || store.target.through != through {
                return Err(Error::Destination);
            }
            if let Some(install) = self.install.take() {
                // A built-in update stores the result of the operation.
                // Recover its right operand before comparing receipts.
                let supplied = match value.input {
                    Input::Computed(k) => match &self.events[k].action {
                        Compute { args, .. } if args.len() == 2 => &args[1],
                        _ => return Err(Error::Destination),
                    },
                    _ => &value.input,
                };
                if self.open.contains(&install.turn)
                    || store.target != install.target
                    || self.path.last() != Some(&install.point)
                    || *supplied != Input::From(install.value)
                {
                    return Err(Error::Destination);
                }
            }
            let leaf = self.supplier(store.receipt.arm_value, &value)?;
            let part = store.receipt.point;
            self.delivery(dst, &store.receipt.transfers, &value.input)?;
            let text = match &value.constant {
                Some(Immediate::String { row, .. }) => Some(*row),
                _ => None,
            };
            let row = match (store.receipt.brace, &value.input) {
                (Some(b), _) if store.receipt.delay().is_some() => b.last,
                _ if target.token != self.outline.vars[slot].token => store.rhs.last,
                (_, Input::Constant)
                    if text.is_some() && (leaf.is_some() || store.receipt.brace.is_some()) =>
                {
                    text.ok_or(Error::Operand)?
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
                _ => value.row.unwrap_or(store.rhs.last),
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
                        rhs: store.rhs,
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
                    rhs: store.rhs,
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

    fn take_input(&mut self, v: Value, path: Site, position: usize) -> Check<Value> {
        if let Input::From(k) = v.input {
            if matches!(self.events[k].action, Save { .. }) {
                let a = self.arguments.remove(&k).ok_or(Error::Operand)?;
                if self.open.contains(&a.turn)
                    || a.call != path
                    || a.index != position
                    || self.path.last() != Some(&a.point)
                {
                    return Err(Error::Operand);
                }
            }
        }
        Ok(v)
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
        let row = calc.finish;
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
                    index: None,
                    base_end: source.token.end,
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
        if let [mir::ProjectionElem::Deref, mir::ProjectionElem::Field(index, _)] =
            place.projection.as_ref()
        {
            let (source, token) = self.outline.projection.take().ok_or(Error::Operand)?;
            let outer = site(self.file, span)?;
            if kind != mir::BorrowKind::Shared
                || self.outline.named(place.local) != Some(source.slot)
                || source.slot >= self.body.arg_count
                || place.local.index() != source.slot + 1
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
        let here = self.path.last().ok_or(Error::Operand)?;
        if let Some(&base) = self.program.temporaries.addresses.saved.get(here) {
            if place.as_local() != Some(base) || !access.direct_shared() {
                return Err(Error::Operand);
            }
            return self.scratch[base.index()].take().ok_or(Error::Operand);
        }
        if let Some(&site) = self
            .program
            .temporaries
            .borrows
            .get(here)
            .filter(|s| !self.outline.borrowed_clones.contains(&s.end))
        {
            let Some(Value {
                input: Input::From(k) | Input::Computed(k),
                ..
            }) = &self.scratch[place.local.index()]
            else {
                return Err(Error::Operand);
            };
            let step = self
                .booleans
                .writes
                .get(k)
                .copied()
                .unwrap_or(self.points[*k]);
            if self.parts[*k] != site.end
                || !self
                    .program
                    .temporaries
                    .supplied(place.local, self.path[step - 1])
                || !matches!(
                    self.events[*k].action,
                    Call { .. } | Build { .. } | Compute { .. }
                )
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
        if access.direct_shared() && self.outline.named(place.local).is_none() {
            if !lowered::pushed_clone(self.tcx, self.body, here.block, place.local) {
                return Err(Error::Operand);
            }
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
                let value = if let Some(read) = lowered::indexing::read(self.body, &a.1) {
                    self.copy_element(read.local, a.0.local, span)?
                } else {
                    match &a.1 {
                        Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_adt() => {
                            self.unit_constructor(a.0.local, c)?
                        }
                        Rvalue::Use(arg) => self.operand(arg, span)?,
                        Rvalue::Ref(_, kind, p) => self.borrow(*kind, *p, span)?,
                        Rvalue::Aggregate(_, args)
                            if lowered::indexing::bounds(
                                self.tcx,
                                self.body.local_decls[a.0.local].ty,
                            )
                            .is_some() =>
                        {
                            let values = args
                                .iter()
                                .map(|o| self.operand(o, span))
                                .collect::<Check<Vec<_>>>()?;
                            if self.range.replace((a.0.local, values)).is_some() {
                                return Err(Error::Operand);
                            }
                            return Ok(());
                        }
                        Rvalue::Aggregate(k, args) => self.assemble(a.0, k, &args.raw, span)?,
                        _ => return Err(Error::Operand),
                    }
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
                    if v.kind.has_lifetimes() {
                        let receipt = self.named[slot].ok_or(Error::Ownership)?;
                        let Write { rhs, .. } = self.events[receipt].action else {
                            return Err(Error::Destination);
                        };
                        self.record(v.declared.end, rhs.last, Inspect { slot, receipt });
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

    // The clone in push_str has a named installation for the
    // diagram. It is discharged by its ordinary discard instead.
    fn temporary_end(&self, loc: mir::Location) -> Option<(Local, Site)> {
        self.program
            .temporaries
            .ends
            .get(&loc)
            .copied()
            .filter(|(l, _)| {
                !matches!(self.scratch[l.index()], Some(Value { input: Input::From(i), .. })
                if self.outline.borrowed_clones.contains(&self.parts[i]))
            })
    }

    fn end_temporary(&mut self, loc: mir::Location, l: mir::Local, site: Site) -> Check<()> {
        let temp = self.scratch[l.index()].take().ok_or(Error::Ownership)?;
        let (Input::From(value) | Input::Computed(value)) = temp.input else {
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
                        .early_writes
                        .remove(&(id - 1))
                        .unwrap_or(self.points[id - 1]);
                    self.early_writes.insert(id, init);
                }
                _ => return Ok(()),
            }
            self.events.swap(id - 1, id);
            self.parts.swap(id - 1, id);
            self.points[id - 1] = self.points[id];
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
                let event = if self.program.formats.promotions.contains_key(&input.source) {
                    self.printed_constant(input.source, input.token, loc)?
                } else if let Some(slot) = self.outline.named(input.source) {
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
                            if matches!(
                                self.events[k].action,
                                Call { .. } | Build { .. } | Borrow { .. }
                            ) =>
                        {
                            k
                        }
                        _ => return Err(Error::Operand),
                    };
                    let step = self
                        .booleans
                        .writes
                        .get(&k)
                        .copied()
                        .unwrap_or(self.points[k]);
                    if !temp.receives(self.body, self.path[step - 1])
                        || self.parts[k] != input.token.end
                    {
                        return Err(Error::Operand);
                    }
                    if temp.whole() {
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
                    slice_of: None,
                    range: None,
                    requires: vec![],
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

    fn walk_statement(&mut self, loc: mir::Location, s: &mir::Statement<'tcx>) -> Check<()> {
        self.path.push(loc);
        if let S::StorageDead(l) = s.kind {
            if self.dead.insert(l, self.path.len()).is_some() {
                return Err(Error::Order);
            }
        }
        if let Some((owner, end)) = self.temporary_end(loc) {
            self.end_temporary(loc, owner, end)?;
            return Ok(());
        }
        if let Some(&site) = self.program.passed.get(&loc) {
            return self.checked_unit(site, s);
        }
        if self.program.controls.contains(&loc) {
            return self.control(s);
        }
        if let Some(&(index, role)) = self.program.formats.steps.get(&loc) {
            self.formatting(loc, index, role)?;
        } else if let Some(step) = self.program.arithmetic.steps.get(&loc).cloned() {
            self.arithmetic(loc, step)?;
        } else if let Some(end) = self.program.vectors.arrays.get(&loc) {
            let path = self.program.vectors.calls[end].path;
            let S::Assign(store) = &s.kind else {
                return Err(Error::Operand);
            };
            let Rvalue::Aggregate(_, args) = &store.1 else {
                return Err(Error::Operand);
            };
            let values = args
                .iter()
                .enumerate()
                .map(|(i, op)| {
                    let v = self.argument(op, s.source_info.span)?;
                    self.take_input(v, path, i).map(Some)
                })
                .collect::<Check<Vec<_>>>()?;
            if self
                .pending_array
                .replace((loc, self.events.len(), values))
                .is_some()
            {
                return Err(Error::Order);
            }
        } else if !self.program.vectors.private.contains(&loc) {
            self.statement(s)?;
        }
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
        let mut prefix = 0;
        let mut seen = BTreeSet::new();
        loop {
            self.arrive(bb)?;
            let block = &body[bb];
            if block.is_cleanup || !seen.insert(bb) {
                return Err(Error::Order);
            }
            for (statement_index, s) in block
                .statements
                .iter()
                .enumerate()
                .skip(std::mem::take(&mut prefix))
            {
                let loc = mir::Location {
                    block: bb,
                    statement_index,
                };
                self.walk_statement(loc, s)?;
            }
            self.path.push(body.terminator_loc(bb));
            let t = block.terminator();
            let loc = body.terminator_loc(bb);
            if let Some((owner, end)) = self.temporary_end(loc) {
                let T::Drop { target, .. } = t.kind else {
                    return Err(Error::Order);
                };
                self.end_temporary(loc, owner, end)?;
                bb = target;
                continue;
            }
            if let Some(&(index, role)) = self.program.formats.steps.get(&loc) {
                let next = match (role, &t.kind) {
                    (Role::Consume, T::SwitchInt { .. }) => {
                        self.program
                            .assertions
                            .get(&bb)
                            .ok_or(Error::Order)?
                            .success
                    }
                    (Role::Leave, T::Goto { target }) => *target,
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
                if let Some(op) = self.program.vectors.allocating(loc) {
                    if !op.result.inner_lifetimes().is_empty() {
                        self.record(op.path.end, op.path.last, PrepareList { head: op.path });
                    }
                }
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
                let value = self.vector(op, args)?;
                self.store(destination, value, op.invocation.span)?;
                bb = next;
                continue;
            }
            bb = match &t.kind {
                T::Goto { target }
                | T::FalseEdge {
                    real_target: target,
                    ..
                } => *target,
                T::SwitchInt { discr, targets } => {
                    let next = self.depart(bb, discr, targets)?;
                    prefix = next.statement_index;
                    next.block
                }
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
                // The compiler did not call a written function here.
                // Consume one scratch and forward its exact supplier.
                // The loan replay will verify the private call edges.
                T::Call {
                    call_source: mir::CallSource::OverloadedOperator,
                    args,
                    destination,
                    target: Some(target),
                    ..
                } if args.len() == 1
                    && !self.program.temporaries.views.calls.contains_key(&loc) =>
                {
                    let [arg] = &args[..] else {
                        return Err(Error::Operand);
                    };
                    let value = self.operand(&arg.node, arg.span)?;
                    let Input::From(supplier) = value.input else {
                        return Err(Error::Operand);
                    };
                    self.slices.insert(self.path.len() - 1, supplier);
                    self.store(*destination, value, t.source_info.span)?;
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
                    let text = crate::steps::call_types::immediate(
                        self.tcx,
                        id,
                        self.body.local_decls[destination.local].ty,
                    ) && matches!(&args[..],[arg] if matches!(&arg.node,Operand::Constant(c)
                            if matches!(c.const_,mir::Const::Val(mir::ConstValue::Slice{..},_))));
                    let reference_call = !text
                        && args.iter().any(|arg| {
                            arg.node
                                .ty(&self.body.local_decls, self.tcx)
                                .walk()
                                .any(|p| p.as_region().is_some())
                        });
                    // fn_span can cover the arguments too. The function
                    // operand carries the path itself, possibly grouped.
                    let index = *call_source == mir::CallSource::OverloadedOperator
                        && self.tcx.trait_of_assoc(id) == self.tcx.lang_items().index_trait();
                    let path = if index {
                        site(self.file, t.source_info.span)?
                    } else {
                        self.outline.callee(self.file, c.span, *call_source)?
                    };
                    let call = self.outline.take_call(path, Some(id))?;
                    let part = call.point;
                    let mut inputs = Vec::new();
                    let mut range = None;
                    let row = call.finish.max(call.wait);
                    for (position, arg) in args.iter().enumerate() {
                        if index && position == 1 {
                            if let Some((key, values)) = self.range.take() {
                                if !matches!(arg.node, Operand::Move(p) if p.as_local() == Some(key))
                                    || self.dead.contains_key(&key)
                                {
                                    return Err(Error::Operand);
                                }
                                range = Some(
                                    lowered::indexing::range(
                                        self.tcx,
                                        self.body.local_decls[key].ty,
                                    )
                                    .ok_or(Error::Operand)?,
                                );
                                for value in values {
                                    inputs.push(value.input);
                                }
                                continue;
                            }
                        }
                        let v = self.operand(&arg.node, arg.span)?;
                        inputs.push(self.take_input(v, path, position)?.input);
                    }
                    if reference_call {
                        let next = self.events.len() + 1;
                        self.record(part, call.finish, Complete { call: next });
                    }
                    let ty = self.body.local_decls[destination.local].ty;
                    let read_type = if index {
                        lowered::indexing::result
                    } else {
                        lowered::classify
                    };
                    let result = read_type(self.tcx, self.file, ty, t.source_info.span)
                        .map_err(|_| Error::Operand)?;
                    let string_view = !id.is_local()
                        && self
                            .tcx
                            .is_diagnostic_item(rustc_span::Symbol::intern("string_as_str"), id);
                    let slice_of = if string_view {
                        let [Input::From(k)] = inputs[..] else {
                            return Err(Error::Operand);
                        };
                        match self.events[k].action {
                            Borrow { source, access, .. }
                                if access.kind == BorrowKind::Shared
                                    && self.outline.vars[source.slot].kind
                                        == if access.through {
                                            Kind::Mutable(Ground::String)
                                        } else {
                                            Kind::STRING
                                        } =>
                            {
                                Some(source.slot)
                            }
                            Read {
                                source,
                                mode: Mode::Copy,
                                ..
                            } if self.outline.vars[source.slot].kind
                                == Kind::Shared(super::words::Ground::String) =>
                            {
                                Some(source.slot)
                            }
                            ref a @ Compute {
                                result: Kind::Shared(Ground::String),
                                ..
                            } if a.reference_element().is_some() => None,
                            Call {
                                result: Kind::Shared(Ground::String),
                                ..
                            } => None,
                            _ => return Err(Error::Operand),
                        }
                    } else {
                        None
                    };
                    let positions = if reference_call || result.has_lifetimes() {
                        parameters::positions(
                            self.tcx,
                            id,
                            params,
                            range.map(|_| inputs.len() - 1),
                        )?
                    } else {
                        vec![]
                    };
                    let requires = if result.is_reference() {
                        let selected = if !id.is_local() {
                            crate::steps::call_types::required(self.tcx, id)
                                .ok_or(Error::Operand)?
                        } else {
                            let local = id.as_local().ok_or(Error::Operand)?;
                            self.program
                                .interfaces
                                .get(&local.local_def_index.as_u32())
                                .ok_or(Error::Operand)?
                                .selected
                                .clone()
                        };
                        RequiredInput::all(&selected, &positions, |n| call.sites.get(n).copied())
                            .ok_or(Error::Operand)?
                    } else {
                        vec![]
                    };
                    let id = self.record(
                        part,
                        row,
                        Call {
                            path,
                            definition,
                            parameters: positions,
                            format: None,
                            views,
                            slice_of,
                            range,
                            requires,
                            args: inputs,
                            result,
                        },
                    );
                    if self.outline.inputs.insert(path, call.sites).is_some() {
                        return Err(Error::Operand);
                    }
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
                T::Return if self.range.is_none() => {
                    for slot in (0..body.arg_count).rev() {
                        let v = &self.outline.vars[slot];
                        if v.mutable && v.kind.is_reference() {
                            self.record(v.scope.end - 1, v.scope.last, Retire { slot });
                        }
                    }
                    break;
                }
                _ => return Err(Error::Order),
            };
            if self.range.is_some() {
                return Err(Error::Operand);
            }
        }
        if !self.retained.is_empty() || self.replacement.is_some() || !self.tested.is_empty() {
            return Err(Error::RuntimeDrop);
        }
        if !self.outline.boolean.passed_by_skip.is_empty()
            || !self.booleans.accepted.is_empty()
            || !self.outline.boolean.stored.is_empty()
            || !self.outline.boolean.inputs.is_empty()
            || !self.outline.tests.is_empty()
            || !self.outline.mentions.is_empty()
            || !self.open.is_empty()
        {
            return Err(Error::Choices);
        }
        if self.pending_array.is_some()
            || self.format_result.is_some()
            || !self.format_inputs.is_empty()
            || !self.outline.borrows.is_empty()
            || self.outline.projection.is_some()
            || !self.outline.loads.is_empty()
            || !self.outline.indexed.is_empty()
            || !self.outline.stores.is_empty()
            || !self.outline.stages.is_empty()
            || self.install.is_some()
            || !self.arguments.is_empty()
            || !self.outline.builds.is_empty()
            || !self.outline.calculations.is_empty()
            || !self.outline.elements.is_empty()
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
        let outline = Outline::read(tcx, file, def, body, program, via)?;
        let retained = elaboration.drops(body, program, via)?;
        Ok(Self {
            tcx,
            file,
            body,
            facts,
            points: vec![],
            pending_array: None,
            path: vec![],
            dead: BTreeMap::new(),
            turns: vec![],
            visits: vec![],
            booleans: boolean::Results::default(),
            early_writes: BTreeMap::new(),
            open: vec![],
            slices: Default::default(),
            named: vec![None; outline.vars.len()],
            discarded: 0,
            range: None,
            scratch: (0..body.local_decls.len()).map(|_| None).collect(),
            format_inputs: BTreeMap::new(),
            format_result: None,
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
            events: observed.events.len(),
            gaps: observed.gaps.len(),
            answers: observed.gaps.iter().map(|g| g.slots.len()).sum(),
            drops,
            loans,
            index: self.tcx.lang_items().index_trait().and_then(|trait_id| {
                self.tcx
                    .associated_items(trait_id)
                    .in_definition_order()
                    .map(|item| item.def_id)
                    .find(|&id| self.tcx.item_name(id).as_str() == "index")
            }),
            string_view: self
                .tcx
                .get_diagnostic_item(rustc_span::Symbol::intern("string_as_str")),
            checks: self
                .path
                .iter()
                .filter_map(|loc| {
                    let &(gate, _) = self.program.gates.get(&loc.block)?;
                    (*loc == self.body.terminator_loc(loc.block)).then_some((
                        gate.assertion,
                        gate.operand,
                        gate.truth,
                    ))
                })
                .collect(),
            addresses: self
                .path
                .iter()
                .filter_map(|loc| self.program.temporaries.addresses.constants.get(loc))
                .chain(
                    self.program
                        .formats
                        .promotions
                        .values()
                        .filter(|p| p.product() && self.path.contains(&p.load)),
                )
                .map(|p| (p.pointer.map_or(p.token, |(site, _)| site), p.steps.clone()))
                .collect(),
            observed,
            positions: self.parts,
            literal,
        })
    }
}

#[cfg(test)]
mod tests;
