//! Check each selected arm against its actual edge and first common
//! successor. Query the unmodified compiler graph for the slot facts
//! at an insertion, including the effects of all other predecessors.
use super::*;
use rustc_mir_dataflow::Analysis;
use std::collections::BTreeMap;

/// A source arm can end on an incoming edge. A tail call can have
/// the join itself as its return target, with no intermediate block.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub(super) enum Cut {
    Before { block: usize, statement: usize },
    Edge { from: usize, to: usize },
}

impl Cut {
    pub(super) fn before(loc: mir::Location) -> Self {
        Cut::Before {
            block: loc.block.index(),
            statement: loc.statement_index,
        }
    }

    pub(super) fn incoming(
        body: &Body<'_>,
        prev: mir::Location,
        here: mir::Location,
    ) -> Check<Self> {
        if here.statement_index != 0 || prev != body.terminator_loc(prev.block) {
            return Err(Error::Order);
        }
        Ok(Cut::Edge {
            from: prev.block.index(),
            to: here.block.index(),
        })
    }

    // Only for the two initialization analyses in places. Neither has
    // early kills. The successful call edge does carry its return effect.
    pub(super) fn seek<'tcx, A: Analysis<'tcx>>(
        &self,
        body: &Body<'tcx>,
        cursor: &mut rustc_mir_dataflow::ResultsCursor<'_, 'tcx, A>,
    ) -> Check<()> {
        match *self {
            Cut::Before { block, statement } => cursor.seek_before_primary_effect(mir::Location {
                block: BasicBlock::from_usize(block),
                statement_index: statement,
            }),
            Cut::Edge { from, to } => {
                let bb = BasicBlock::from_usize(from);
                let target = BasicBlock::from_usize(to);
                cursor.seek_after_primary_effect(body.terminator_loc(bb));
                match &body[bb].terminator().kind {
                    T::Call {
                        destination,
                        target: Some(next),
                        ..
                    } if *next == target => {
                        cursor.apply_custom_effect(|analysis, state| {
                            analysis.apply_call_return_effect(
                                state,
                                bb,
                                mir::CallReturnPlaces::Call(*destination),
                            )
                        });
                    }
                    // Neither analysis refines whole roots on a switch.
                    T::SwitchInt { targets, .. } if targets.all_targets().contains(&target) => {}
                    T::FalseEdge {
                        real_target: next, ..
                    }
                    | T::Goto { target: next }
                    | T::Drop { target: next, .. }
                    | T::Assert { target: next, .. }
                        if *next == target => {}
                    _ => return Err(Error::Order),
                }
            }
        }
        Ok(())
    }
}

pub(super) struct Visit {
    /// Path indices just after the test and on entry to the join.
    pub(super) first: usize,
    /// Instruction on the real edge into the arm, beyond any
    /// empty pre-binding block with an imaginary successor.
    pub(super) entry: usize,
    after: usize,
    join: BasicBlock,
}

impl<'tcx> Machine<'_, 'tcx> {
    // A pattern can mention a place without reading it. When it
    // needs the tag, the assignment reads the place. Only the
    // private integer travels on to the switch as an operand.
    pub(super) fn control(&mut self, bb: BasicBlock, s: &mir::Statement<'tcx>) -> Check<()> {
        let tag = match &s.kind {
            S::PlaceMention(_) => return Ok(()),
            S::Assign(pair) => pair,
            _ => return Err(Error::Choices),
        };
        if let Rvalue::BinaryOp(_, args) = &tag.1 {
            let switch = self.program.switches.get(&bb).ok_or(Error::Choices)?;
            let test = switch
                .matching
                .as_ref()
                .filter(|_| switch.series.is_some())
                .ok_or(Error::Choices)?;
            let operand = match (&args.0, &args.1) {
                (constant, copy @ Operand::Copy(_)) | (copy @ Operand::Copy(_), constant)
                    if matches!(constant, Operand::Constant(_)) =>
                {
                    copy
                }
                _ => return Err(Error::Choices),
            };
            let value = if let (Some(inspect), Operand::Copy(place)) = (&test.through, operand) {
                let id =
                    self.inspect_pointer(*place, inspect.pointer, test.span, inspect.explicit)?;
                Value {
                    input: Input::From(id),
                    row: Some(self.events[id].row),
                    constant: None,
                }
            } else {
                self.operand(operand, test.span)?
            };
            return self.store(tag.0, value, test.span);
        }
        let Rvalue::Discriminant(place) = tag.1 else {
            return Err(Error::Choices);
        };
        let span = s.source_info.span;
        let test = self
            .program
            .switches
            .get(&bb)
            .and_then(|s| s.matching.as_ref())
            .filter(|t| t.tagged && t.span == span)
            .ok_or(Error::Choices)?;
        let local = place.local;
        let id = if let Some(inspect) = &test.through {
            self.inspect_pointer(place, inspect.pointer, span, inspect.explicit)?
        } else if !place.projection.is_empty() {
            return Err(Error::Operand);
        } else if let Some(slot) = self.outline.named(local) {
            let receipt = self.named[slot].ok_or(Error::Ownership)?;
            let token = self.operand_token(slot, span)?;
            let source = Place::named(slot, token);
            self.record(
                token.end,
                token.first,
                Read {
                    source,
                    receipt,
                    mode: Mode::Discriminant,
                    field: None,
                },
            )
        } else {
            // The call supplies the test. Leave its whole result
            // in the original place until its own drop or close.
            let Input::From(id) = self.scratch[local.index()]
                .as_ref()
                .ok_or(Error::Operand)?
                .input
            else {
                return Err(Error::Operand);
            };
            let Call { path, result, .. } = &self.events[id].action else {
                return Err(Error::Operand);
            };
            let (_, fork) = self.outline.tests.front().ok_or(Error::Choices)?;
            if !span.at_least_rust_2024()
                || !result.marked_result()
                || local == mir::RETURN_PLACE
                || id + 1 != self.events.len()
                || site(self.file, span)? != fork.test
                || path.start < fork.test.start
                || path.end > fork.test.end
                || self.parts[id] != fork.test.end
                || self.tested.insert(local, self.turns.len()).is_some()
            {
                return Err(Error::Choices);
            }
            id
        };
        let value = Value {
            input: Input::From(id),
            row: Some(self.events[id].row),
            constant: None,
        };
        self.store(tag.0, value, span)
    }

    // The instruction doing the read can be either a
    // discriminant assignment or a scalar switch. Its date
    // is independent of the last demand for the pointer.
    fn inspect_pointer(
        &mut self,
        place: mir::Place<'tcx>,
        local: Local,
        span: Span,
        explicit: bool,
    ) -> Check<Id> {
        if place.local != local || !matches!(place.projection.as_ref(), [mir::PlaceElem::Deref]) {
            return Err(Error::Operand);
        }
        let slot = self.outline.named(local).ok_or(Error::Binding)?;
        let pointer = &self.body.local_decls[local];
        let (Kind::Shared(inner) | Kind::Mutable(inner)) =
            lowered::classify(self.tcx, self.file, pointer.ty, span).map_err(|_| Error::Operand)?
        else {
            return Err(Error::Operand);
        };
        let var = &self.outline.vars[slot];
        let temporary = var.subject;
        let (source, base) = if let Some(subject) = temporary {
            if explicit || site(self.file, span)? != subject {
                return Err(Error::Operand);
            }
            (Place::named(slot, var.token), subject)
        } else if explicit {
            self.written_pointer(local, span)?
        } else {
            let at = token(self.file, span, false)?;
            (Place::named(slot, at), at)
        };
        Ok(self.record(
            temporary.map_or(source.token.end, |at| at.end),
            base.last,
            Load {
                source,
                field: None,
                result: Kind::Value(inner),
                receipt: self.named[slot].ok_or(Error::Ownership)?,
                implicit: false,
                base_end: base.end,
                direct: None,
            },
        ))
    }

    // Re-read the switch outcomes implied by the selected member.
    // This matters even for the same sequence of blocks. A later
    // private tag test can distinguish two hits of a shared entry.
    fn answers(&self, bb: BasicBlock, t: &Turn) -> Check<()> {
        let Some(trial) = &t.trial else { return Ok(()) };
        let outcomes = self
            .program
            .switches
            .get(&bb)
            .and_then(|s| s.answers(trial.choice))
            .ok_or(Error::Choices)?;
        if outcomes.len() != trial.tests.len() {
            return Err(Error::Choices);
        }
        let hit = t.selector().ok_or(Error::Choices)?;
        let key = |index| t.fork.arms.iter().flat_map(Arm::selectors).nth(index);
        for (i, (probe, actual)) in trial.tests.iter().zip(outcomes).enumerate() {
            let expected = match probe {
                Probe::Table => match hit {
                    Selector::Variant(n) => {
                        let last = self.body[bb].statements.last().ok_or(Error::Choices)?;
                        let S::Assign(pair) = &last.kind else {
                            return Err(Error::Choices);
                        };
                        let Rvalue::Discriminant(p) = pair.1 else {
                            return Err(Error::Choices);
                        };
                        let def = p
                            .ty(self.body, self.tcx)
                            .ty
                            .ty_adt_def()
                            .ok_or(Error::Choices)?;
                        let (_, tag) = def.discriminants(self.tcx).nth(n).ok_or(Error::Choices)?;
                        Some(tag.val)
                    }
                    Selector::Bits(v) => Some(v),
                    Selector::Rest => None,
                    _ => return Err(Error::Choices),
                },
                Probe::Keys(group) => match hit {
                    Selector::Bits(v) if group.iter().any(|&k| key(k) == Some(hit)) => Some(v),
                    _ => None,
                },
                Probe::Low(k) if trial.tests.get(i + 1) == Some(&Probe::High(*k)) => None,
                Probe::Low(k) | Probe::High(k) => (key(*k) != Some(hit)).then_some(0),
            };
            if actual != expected {
                return Err(Error::Choices);
            }
        }
        Ok(())
    }

    pub(super) fn depart(
        &mut self,
        bb: BasicBlock,
        discr: &Operand<'tcx>,
        targets: &mir::SwitchTargets,
    ) -> Check<BasicBlock> {
        let (edge, fork) = self.outline.tests.pop_front().ok_or(Error::Choices)?;
        let switch = self.program.switches.get(&bb).ok_or(Error::Choices)?;
        let (arm, trial) = switch.select(edge).ok_or(Error::Choices)?;
        let span = switch.matching.as_ref().map_or_else(
            || self.body[bb].terminator().source_info.span,
            |test| test.span,
        );
        let input = if let Some(inspect) = switch
            .matching
            .as_ref()
            .filter(|test| !test.tagged && matches!(discr, Operand::Copy(_)))
            .and_then(|test| test.through.as_ref())
        {
            let Operand::Copy(place) = discr else {
                return Err(Error::Operand);
            };
            Input::From(self.inspect_pointer(*place, inspect.pointer, span, inspect.explicit)?)
        } else {
            self.operand(discr, span)?.input
        };
        let first = self.path.len();
        let body = self.body;
        // Every interior block is an exact scalar switch or one
        // private comparison with its switch. The ordered tests in
        // this trial account for them. Keep their full CFG dates.
        let next = switch
            .cross(body, targets, edge, |n| {
                self.path
                    .extend(
                        (0..=body[n].statements.len()).map(|statement_index| mir::Location {
                            block: n,
                            statement_index,
                        }),
                    );
            })
            .ok_or(Error::Choices)?;
        self.open.push(self.turns.len());
        let candidate = self.body[next].statements.is_empty()
            && matches!(self.body[next].terminator().kind, T::FalseEdge { .. });
        self.visits.push(Visit {
            first,
            entry: self.path.len() + usize::from(candidate),
            after: 0,
            join: switch.join,
        });
        let turn = Turn {
            fork,
            input,
            arm,
            trial,
            start: self.events.len(),
            end: 0,
        };
        self.answers(bb, &turn)?;
        self.turns.push(turn);
        Ok(next)
    }

    // Consume the actual anonymous enum place. A match must
    // reach this Drop on the common stretch. An if let must
    // reach it with the chosen alternative still open.
    pub(super) fn destroy_test(&mut self, bb: BasicBlock, i: usize, temp: Value) -> Check<()> {
        let t = &self.turns[i];
        let Input::From(value) = temp.input else {
            return Err(Error::Operand);
        };
        if t.input != Input::From(value) {
            return Err(Error::Operand);
        }
        let scope = match t.fork.arms[0].label {
            Label::Let { .. } => {
                if self.open.last() != Some(&i) {
                    return Err(Error::Choices);
                }
                t.fork.arms[0].body.ok_or(Error::Choices)?
            }
            Label::Case { .. } => {
                if self.visits[i].join != bb || self.open.contains(&i) || self.events.len() != t.end
                {
                    return Err(Error::Choices);
                }
                let extent = t.fork.extent;
                self.outline
                    .match_statements
                    .get(&extent.start)
                    .copied()
                    .unwrap_or(extent)
            }
            _ => return Err(Error::Choices),
        };
        let at = site(self.file, self.body[bb].terminator().source_info.span)?;
        if at.end != scope.end || at.start + 1 != at.end {
            return Err(Error::Scope);
        }
        let completed = self.outline.completion(scope);
        self.record(
            completed.end,
            completed.last,
            Drop {
                value,
                cause: Cause::Test { turn: i, completed },
            },
        );
        Ok(())
    }

    pub(super) fn arrive(&mut self, bb: BasicBlock) -> Check<()> {
        while let Some(&i) = self.open.last() {
            let visit = &mut self.visits[i];
            if visit.join != bb {
                break;
            }
            visit.after = self.path.len();
            let turn = &mut self.turns[i];
            turn.end = self.events.len();
            // An empty block still writes unit, inside its own span.
            // The implicit skip writes it at the zero-width right end.
            // A condition can have storage deaths on either edge.
            let arm = &turn.fork.arms[turn.arm];
            let boundary = if matches!(turn.fork.arms[0].label, Label::Let { .. })
                && matches!(turn.input,Input::From(k) if matches!(&self.events[k].action,Call{result,..} if result.needs_drop()))
            {
                let id = if turn.arm == 0 {
                    turn.end.checked_sub(1).ok_or(Error::Order)?
                } else {
                    turn.start
                };
                if id < turn.start
                    || id >= turn.end
                    || !matches!(self.events[id].action,Drop{cause:Cause::Test{turn:k,..},..} if k==i)
                {
                    return Err(Error::Order);
                }
                Some(self.points[id])
            } else {
                None
            };
            let mut witnessed = false;
            for (j, &loc) in self.path[visit.entry..visit.after].iter().enumerate() {
                let block = &self.body[loc.block];
                let span = if let Some(stmt) = block.statements.get(loc.statement_index) {
                    if !matches!(stmt.kind, S::Assign(_)) {
                        continue;
                    }
                    stmt.source_info.span
                } else {
                    let t = block.terminator();
                    if !matches!(t.kind, T::Call { .. } | T::SwitchInt { .. }) {
                        continue;
                    }
                    t.source_info.span
                };
                // Even the unit write on an empty or implicit
                // alternative must lie on the right side of the drop.
                if boundary.is_some_and(|p| (visit.entry + j < p) != (turn.arm == 0)) {
                    return Err(Error::Order);
                }
                // A generated operation belongs to its written
                // invocation, already identified at the sink. A
                // library span alone cannot witness an arm.
                let at = match self.program.invocation(loc) {
                    Some(invocation) => invocation,
                    // The only remaining generated assignment
                    // admitted by lowered::statement builds a range.
                    // Machine::trace requires the Index call to move
                    // that key at the end of this very block. Let
                    // its written brackets witness the arm.
                    None if lowered::indexing::generated(span) => continue,
                    None => site(self.file, span)?,
                };
                if let Some(region) = arm.body {
                    witnessed |= region.start <= at.start && at.end <= region.end;
                } else {
                    if at.start != turn.fork.extent.end
                        || at.end != at.start
                        || witnessed
                        || !matches!(block.statements.get(loc.statement_index).map(|s| &s.kind),
                            Some(S::Assign(pair)) if matches!(&pair.1,
                                Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_unit()))
                    {
                        return Err(Error::Choices);
                    }
                    witnessed = true;
                }
            }
            if !witnessed {
                return Err(Error::Choices);
            }
            self.open.pop();
        }
        Ok(())
    }

    // Follow the physical suffix back through private locals. A
    // declaration has no final move. Each adjustment has its own
    // reborrow. Only exits and bookkeeping can separate these
    // transfers. Machine::borrow and operand consumed those exact
    // locals, and the loan checker accounts for their full regions.
    pub(super) fn delivery(
        &self,
        mut dst: Local,
        steps: &[outline::Transfer],
        supplier: &Input,
    ) -> Check<()> {
        use outline::Transfer;
        let mut path = self.path.iter().enumerate().rev();
        'transfers: for step in steps {
            let (a, span) = loop {
                let (i, &loc) = path.next().ok_or(Error::Destination)?;
                let bb = &self.body[loc.block];
                if let Some(stmt) = bb.statements.get(loc.statement_index) {
                    match &stmt.kind {
                        S::Assign(a) => break (a, stmt.source_info.span),
                        S::StorageLive(_) | S::StorageDead(_) => continue,
                        _ => return Err(Error::Destination),
                    }
                } else if let (
                    Transfer::Slice,
                    T::Call {
                        call_source: mir::CallSource::OverloadedOperator,
                        args,
                        destination,
                        ..
                    },
                ) = (step, &bb.terminator().kind)
                {
                    let [input] = &args[..] else {
                        return Err(Error::Destination);
                    };
                    let Operand::Move(source) = input.node else {
                        return Err(Error::Destination);
                    };
                    if destination.as_local() != Some(dst)
                        || !matches!(supplier, Input::From(id) if self.slices.get(&i) == Some(id))
                    {
                        return Err(Error::Destination);
                    }
                    dst = source.as_local().ok_or(Error::Destination)?;
                    if self.outline.named(dst).is_some() {
                        return Err(Error::Destination);
                    }
                    continue 'transfers;
                } else if !matches!(bb.terminator().kind, T::Drop { .. } | T::Goto { .. }) {
                    return Err(Error::Destination);
                }
            };
            if a.0.as_local() != Some(dst) {
                return Err(Error::Destination);
            }
            dst = match (step, &a.1) {
                (Transfer::Move(at), Rvalue::Use(Operand::Move(p)))
                    if site(self.file, span)? == *at =>
                {
                    p.as_local().ok_or(Error::Destination)?
                }
                (Transfer::Reborrow(expected), Rvalue::Ref(_, kind, p)) => {
                    let actual =
                        lowered::access(*kind, *p, span).map_err(|_| Error::Destination)?;
                    if !actual.through || actual.kind != *expected {
                        return Err(Error::Destination);
                    }
                    p.local
                }
                _ => return Err(Error::Destination),
            };
            if self.outline.named(dst).is_some() {
                return Err(Error::Destination);
            }
        }
        Ok(())
    }

    // Between the previous public effect and the next one there
    // can be private work, or a change of arm with no public event.
    // An index n means just after n MIR operations on this visit.
    // This is the common bracket, also for loans on a straight path.
    pub(super) fn bracket(
        &self,
        g: &Gap,
        events: &[Event],
        turns: &[Turn],
        loans: &loans::Evidence,
    ) -> Check<Bracket> {
        if turns.len() != self.visits.len() || g.cut > self.points.len() {
            return Err(Error::Choices);
        }
        let start = g.byte(&self.file.lines);
        let end_of_gap = g.inline.unwrap_or(self.file.lines[g.last - 1]);
        let mut first = g.cut.checked_sub(1).map_or(0, |k| self.points[k]);
        let mut last = self.path.len().checked_sub(1).ok_or(Error::Order)?;
        let mut join = None;
        for (turn, visit) in turns.iter().zip(&self.visits) {
            if start >= turn.fork.extent.end {
                first = first.max(visit.after);
            } else if end_of_gap < turn.fork.test.end {
                last = last.min(visit.first.checked_sub(1).ok_or(Error::Order)?);
            } else if turn.fork.arms[turn.arm]
                .body
                .is_some_and(|arm| arm.start < start && end_of_gap < arm.end)
            {
                first = first.max(visit.entry);
                last = last.min(visit.after);
                join = Some(join.map_or(visit.after, |j: usize| j.min(visit.after)));
            }
        }
        // Even a Copy local has a storage end, with no public
        // destruction to date it. Stay on the same side of every
        // such end as the written insertion. This also puts a gap
        // after a nested scope beyond all its silent deaths.
        for v in &self.outline.vars {
            if let Some(&dead) = self.dead.get(&v.local) {
                if v.scope.end <= start {
                    first = first.max(dead);
                } else if end_of_gap < v.scope.end {
                    last = last.min(dead - 1);
                } else {
                    return Err(Error::Scope);
                }
            }
        }
        // A private pointer can die before a reborrow's last use.
        // Its death has no mark but constrains the cut just as a
        // named base does. Use the actual StorageDead on this walk.
        for &after in &loans.private_ends {
            let loc = self.path[after - 1];
            let original = outline::storage_end(self.file, &self.program.formats, self.body, loc)?;
            let end = self.outline.completion(original);
            if end.end <= start {
                first = first.max(after);
            } else if end_of_gap < end.end {
                last = last.min(after - 1);
            } else {
                return Err(Error::Scope);
            }
        }

        // A semicolon can intercept an outward unit delivery.
        // The actual call may already have returned, even before
        // a silent storage end above. Only an inactive destination
        // or the caller can have received that unit.
        let mut next = g.cut;
        let intercept = self.points.get(next).is_some_and(|&end| end <= first);
        if intercept {
            match events[next].action {
                Write { target, .. } => {
                    let v = &self.outline.vars[target.slot];
                    if v.kind != Kind::UNIT
                        || v.uninitialized
                        || v.token.start >= start
                        || g.active.contains(&target.slot)
                    {
                        return Err(Error::Order);
                    }
                }
                Return { .. } if self.body.return_ty().is_unit() => {}
                _ => return Err(Error::Order),
            }
            next += 1;
        }
        if let Some(&point) = self.points.get(next) {
            last = last.min(point.checked_sub(1).ok_or(Error::Order)?);
        }
        if first > last {
            return Err(Error::Order);
        }
        // At an intercepted delivery place the edit at the first
        // legal point. Still check demand through the entire wait.
        let steady_through = last;
        if intercept {
            last = first;
        }
        Ok(Bracket {
            first,
            last,
            steady_through,
            join,
        })
    }

    pub(super) fn cuts(&self, h: &History, loans: &loans::Evidence) -> Check<Vec<Cut>> {
        if h.turns.is_empty() && !loans.checks_edits() {
            return Ok(vec![]);
        }
        h.gaps
            .iter()
            .map(|g| {
                let bracket = self.bracket(g, &h.events, &h.turns, loans)?;
                // The first admissible point has already counted the last
                // public write, move or completed join. Ground private work
                // through the rest of the bracket cannot change those facts.
                bracket.point(&self.path, self.body, bracket.first)
            })
            .collect()
    }
}

pub(super) struct Bracket {
    pub first: usize,
    pub last: usize,
    pub steady_through: usize,
    // At this index we must stop *on* the selected incoming edge.
    join: Option<usize>,
}

impl Bracket {
    fn point(&self, path: &[mir::Location], body: &Body<'_>, at: usize) -> Check<Cut> {
        if !(self.first..=self.last).contains(&at) {
            return Err(Error::Order);
        }
        let loc = path.get(at).ok_or(Error::Order)?;
        if self.join == Some(at) {
            let prev = path
                .get(at.checked_sub(1).ok_or(Error::Order)?)
                .ok_or(Error::Order)?;
            Cut::incoming(body, *prev, *loc)
        } else {
            Ok(Cut::before(*loc))
        }
    }
}

/// All compiler points of *one* physical insertion. Each point has
/// its own exact predictions for absence and prior installation, in
/// scope order. A shared instruction joins all its predecessors. A
/// selected edge joins only the prefixes leading to that edge.
struct Selected {
    ways: u64,
    bits: Vec<(bool, bool)>,
    children: Vec<Vec<bool>>,
}

struct Frontier {
    points: BTreeMap<Cut, Selected>,
    slots: BTreeMap<Slot, Witnesses>,
}

#[derive(Default)]
struct Witnesses {
    missing: bool,
    children: Vec<Child>,
    seen: bool,
    used: bool,
    installed: bool,
    invalid: bool,
    // Arrivals can demand different loans. From the same prefix,
    // liveness has already included every continuation.
    holders: BTreeMap<Vec<usize>, Vec<Held>>,
}

#[derive(Clone, Default)]
struct Child {
    missing: bool,
    used: bool,
}

#[derive(PartialEq, Eq, Clone)]
struct Held {
    field: Option<usize>,
    issue: Site,
    access: Access,
    by: Keeping,
}

#[derive(PartialEq, Eq, Clone)]
enum Keeping {
    Named(Slot),
    Parameter(Slot),
    Waiting { argument: Site, call: Site },
    Lifetime(Slot, Option<Id>, Option<(Id, Id)>),
}

impl Witnesses {
    fn holds(
        &mut self,
        slot: Slot,
        var: &lowered::Root,
        h: &History,
        a: &Answer,
        prefix: &[usize],
    ) -> Check<()> {
        self.invalid |= a.invalid.is_some();
        let mut all = Vec::new();
        for d in &a.demands {
            let Borrow {
                source,
                access,
                receipt,
                ref field,
            } = h.events[d.issue].action
            else {
                return Err(Error::Operand);
            };
            let by = match d.by {
                Holder::Storage { .. } | Holder::Element { .. } | Holder::Replaced { .. } => {
                    return Err(Error::Ownership)
                }
                Holder::Parameter { slot } => {
                    if !h
                        .events
                        .iter()
                        .any(|e| matches!(e.action,Enter{slot:s} if s==slot))
                        || !h
                            .events
                            .iter()
                            .any(|e| matches!(e.action,Retire{slot:s} if s==slot))
                    {
                        return Err(Error::Ownership);
                    }
                    Keeping::Parameter(slot)
                }
                Holder::Named { slot, receipt } => {
                    if !matches!(h.shared.references.get(&receipt),
                        Some(r) if r.slot == slot && h.shared.obligations(r.origin).contains(&d.issue))
                    {
                        return Err(Error::Ownership);
                    }
                    Keeping::Named(slot)
                }
                Holder::Lifetime {
                    slot,
                    receipt,
                    argument,
                } => {
                    if let Some(r) = receipt {
                        let name = h.shared.references.get(&r).ok_or(Error::Ownership)?;
                        if name.slot != slot || h.shared.obligations(name.origin).contains(&d.issue)
                        {
                            return Err(Error::Ownership);
                        }
                    }
                    if let Some((operand, call)) = argument {
                        if !matches!(&h.events[call].action,Call{args,..} if args.contains(&Input::From(operand)))
                        || !h.shared.contributors(operand).iter().any(|&k|
                            matches!(h.events[k].action,Read{source,receipt:r,..}|Borrow{source,receipt:r,..}
                                if source.slot==slot && Some(r)==receipt))
                        {
                            return Err(Error::Operand);
                        }
                    }
                    Keeping::Lifetime(slot, receipt, argument)
                }
                Holder::Argument { operand, call } => {
                    let Call { path, .. } = h.events[call].action else {
                        return Err(Error::Operand);
                    };
                    let waiting = h.shared.arguments.get(&operand).ok_or(Error::Operand)?;
                    if waiting.call != call || !h.shared.kept(waiting).any(|k| k == d.issue) {
                        return Err(Error::Ownership);
                    }
                    let argument = match h.events[operand].action {
                        Borrow { source, .. } | Read { source, .. } => source.token,
                        Call { path, .. } => path,
                        _ => return Err(Error::Operand),
                    };
                    Keeping::Waiting {
                        argument,
                        call: path,
                    }
                }
            };
            let field = field.as_ref().map(|f| f.index);
            let state = match field {
                Some(i) if !access.through => a.fields.get(i).ok_or(Error::Ownership)?.state,
                _ => a.state,
            };
            if slot != source.slot
                || state != State::Full(receipt)
                || !h.shared.loans.get(&d.issue).is_some_and(|loan| {
                    loan.owner == source.slot && loan.field == field && loan.receipt == receipt
                })
            {
                return Err(Error::Ownership);
            }
            all.push(Held {
                field,
                issue: source.token,
                access,
                by,
            });
        }
        for (i, c) in a.fields.iter().enumerate() {
            if !all
                .iter()
                .zip(&a.demands)
                .filter_map(|(x, d)| var.members.meet(x.field, Some(i)).then_some(d))
                .eq(&c.demands)
                || c.invalid != a.invalid
                || c.hidden_by != a.hidden_by
            {
                return Err(Error::Ownership);
            }
        }
        if self
            .holders
            .insert(prefix.to_vec(), all.clone())
            .is_some_and(|old| old != all)
        {
            return Err(Error::Choices);
        }
        Ok(())
    }
}

/// The compiler joins absence and prior installation. Later uses
/// and installations are obtained independently by following actual
/// consumers of the incoming receipts on the ordinary continuations.
pub(super) fn join(
    facts: &places::Verified,
    program: &lowered::Program,
    proofs: &mut Paths<Proof>,
) -> Check<()> {
    let mut visits = BTreeMap::new();
    for (i, path) in proofs.iter().enumerate() {
        let way = 1u64.checked_shl(i as u32).ok_or(Error::Choices)?;
        let h = &path.value.observed;
        if path.value.cuts.len() != h.gaps.len() {
            return Err(Error::Scope);
        }
        for (g, &cut) in h.gaps.iter().zip(&path.value.cuts) {
            let prefix = h
                .turns
                .iter()
                .take_while(|t| {
                    (t.fork.test.last, t.fork.test.end) < (g.first, g.inline.unwrap_or(0))
                })
                .map(|t| t.arm)
                .collect::<Vec<_>>();
            let frontier = visits.entry(g.key()).or_insert_with(|| Frontier {
                points: BTreeMap::new(),
                slots: g
                    .active
                    .iter()
                    .map(|&s| {
                        (
                            s,
                            Witnesses {
                                children: vec![Child::default(); program.roots[s].members.len()],
                                ..Default::default()
                            },
                        )
                    })
                    .collect(),
            });
            if g.active.len() != g.slots.len() || !g.active.iter().eq(frontier.slots.keys()) {
                return Err(Error::Scope);
            }
            let at = frontier.points.entry(cut).or_insert_with(|| Selected {
                ways: 0,
                bits: vec![(false, false); g.active.len()],
                children: g
                    .slots
                    .iter()
                    .map(|a| vec![false; a.fields.len()])
                    .collect(),
            });
            if at.ways & way != 0 {
                return Err(Error::Scope);
            }
            at.ways |= way;
            for ((((&slot, w), a), (missing, prior)), children) in frontier
                .slots
                .iter_mut()
                .zip(&g.slots)
                .zip(&mut at.bits)
                .zip(&mut at.children)
            {
                let var = &program.roots[slot];
                let absent = |s| matches!(s, State::Moved(_) | State::Empty);
                *missing |= absent(a.state);
                if a.fields.len() != w.children.len() || children.len() != a.fields.len() {
                    return Err(Error::Scope);
                }
                // A missing descendant prevents a read of its ancestor.
                // It does not by itself erase that ancestor's move-path bit.
                for ((c, f), bit) in w.children.iter_mut().zip(&a.fields).zip(children) {
                    *bit |= absent(f.state);
                    c.used |= matches!(f.state, State::Full(_))
                        && f.demands.is_empty()
                        && f.take == Some(false);
                }
                *prior |= a.state != State::Empty;
                // Replay has already checked this receipt's last use
                // and this declaration's installations on the walk.
                // For a full, unborrowed value only a future use
                // prevents a take. The waiting inputs are checked
                // separately and themselves prevent a take.
                w.holds(slot, var, h, a, &prefix)?;
                w.used |= matches!(a.state, State::Full(_))
                    && a.demands.is_empty()
                    && a.take == Some(false);
                w.installed |= a.state == State::Empty && !a.assign;
            }
        }
    }
    // Every point has passed the instruction-by-instruction check.
    // Match the gap answers there before taking the union for one edit.
    for (&(first, _), frontier) in &mut visits {
        for (&cut, at) in &frontier.points {
            // Every ordinary word reaching this position must have
            // selected it, even if another word pays for the same bits.
            if facts.ways(cut)? != at.ways {
                return Err(Error::Order);
            }
            for (((&slot, w), &expected), children) in
                frontier.slots.iter_mut().zip(&at.bits).zip(&at.children)
            {
                let (missing, seen) = facts.bits(cut, slot)?;
                let supplied = facts.children(cut, slot)?;
                let wrong = if program.roots[slot].ty.is_reference() {
                    !supplied.is_empty() || children.iter().any(|&x| x != missing)
                } else {
                    supplied != children
                };
                if expected != (missing, seen) || wrong {
                    return Err(Error::Joined {
                        gap: first,
                        slot,
                        reason: "availability or prior installation",
                    });
                }
                for (child, &absent) in w.children.iter_mut().zip(children) {
                    child.missing |= absent;
                }
                w.missing |= missing;
                w.seen |= seen;
            }
        }
    }
    for proof in proofs.values_mut() {
        for g in &mut proof.observed.gaps {
            let slots = &visits[&g.key()].slots;
            for (&slot, a) in g.active.iter().zip(&mut g.slots) {
                let w = &slots[&slot];
                let binding = &program.roots[slot];
                let held = w.holders.values().flatten().collect::<Vec<_>>();
                let locked = held.iter().any(|x| x.access.kind == BorrowKind::Mutable);
                let installed = !w.missing && !w.invalid && a.hidden_by.is_none();
                a.read = installed && !locked && w.children.iter().all(|c| !c.missing);
                let indirect = binding.ty.is_reference();
                let writable = if indirect {
                    binding.ty.is_mutable_reference()
                } else {
                    binding.mutable
                };
                let members = &binding.members;
                for (i, f) in a.fields.iter_mut().enumerate() {
                    let mut any = false;
                    let mut blocked = false;
                    for x in &held {
                        if members.meet(x.field, Some(i)) {
                            any = true;
                            blocked |= x.access.kind == BorrowKind::Mutable;
                        }
                    }
                    let present = installed
                        && !members.sum()
                        && members[i].visible
                        && members.parent_of(i).is_none_or(|p| !w.children[p].missing);
                    f.read = present
                        && !blocked
                        && w.children[members.subtree(Some(i))]
                            .iter()
                            .all(|c| !c.missing);
                    f.assign = present && writable && !any;
                    f.exclusive = f.assign && f.read;
                    f.take = members[i]
                        .moves()
                        .then_some(!indirect && f.read && !any && !w.children[i].used);
                }
                a.exclusive = a.read && binding.mutable && held.is_empty();
                a.take = binding
                    .ty
                    .moves()
                    .then_some(a.read && held.is_empty() && !w.used);
                a.assign = a.hidden_by.is_none()
                    && held.iter().all(|x| x.access.through)
                    && (binding.mutable || (!w.seen && !w.installed));
                if let Some(t) = &mut a.through {
                    t.read = a.read;
                    t.write = a.read && held.is_empty();
                }
            }
        }
    }
    Ok(())
}

#[test]
fn every_point_in_the_bracket_preserves_the_active_roots() {
    use crate::steps::compiler_test::with_compiler;
    for source in [
        "21/positions",
        "21/frontiers",
        "21/braces",
        "22/messages",
        "24/redirect",
        "36/detached",
    ] {
        with_compiler(source, move |tcx, file| {
            let mut caught = BTreeSet::new();
            for def in tcx.hir_body_owners() {
                let name = tcx.def_path_str(def);
                let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
                let facts =
                    rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
                let b = &facts.body;
                let elaboration = runtime::Runtime::new(tcx, b).unwrap();
                let mut census = places::Census::new(tcx, b, &program).unwrap();
                let mut spans = vec![];
                for path in program.normal.iter() {
                    let mut m =
                        Machine::for_path(tcx, &file, def, &program, &path.via, &elaboration)
                            .unwrap();
                    let mut h = m.trace().unwrap();
                    census.visit(&m, &h).unwrap();
                    let loans = loans::check(&m, &mut h).unwrap();
                    for g in &h.gaps {
                        let r = m.bracket(g, &h.events, &h.turns, &loans).unwrap();
                        if (name == "copied" && g.first == 6)
                            || (name == "called" && g.first == 12)
                            || (name == "inside" && g.first == 19)
                        {
                            assert_eq!(r.first, r.last, "{name}");
                            caught.insert(g.first);
                        }
                        if source == "36/detached" && matches!(g.first, 10 | 23) {
                            let dead = *loans.private_ends.first().unwrap();
                            assert_eq!(loans.private_ends.len(), 1);
                            let at = site(&file, b.source_info(m.path[dead - 1]).span).unwrap();
                            // The base of &mut s dies at the actual ';'.
                            // In separate, an edit can leave this ';'
                            // on its own. In grouped, the match needs it.
                            assert_eq!(
                                (g.last, at.last),
                                if g.first == 10 { (11, 10) } else { (23, 22) }
                            );
                            assert!(dead <= r.first);
                            caught.insert(g.first);
                        }
                        let points = (r.first..=r.last)
                            .map(|n| r.point(&m.path, b, n).unwrap())
                            .collect::<Vec<_>>();
                        spans.push((g.first, g.active.clone(), points));
                    }
                }
                let verified = census.verify(tcx, b).unwrap();
                if name == "first" {
                    // The unretained exit drop can be crossed on the
                    // moving prefix. Both prefixes reach every point.
                    let ends: Vec<_> = spans
                        .iter()
                        .filter(|(row, _, _)| *row == 25)
                        .map(|(_, _, ps)| (ps[0], *ps.last().unwrap()))
                        .collect();
                    assert_eq!(ends.len(), 2);
                    assert_eq!(ends[0].0, ends[1].0);
                    assert_ne!(ends[0].1, ends[1].1);
                    for (a, b) in ends {
                        assert_eq!(verified.ways(a).unwrap(), 3);
                        assert_eq!(verified.ways(b).unwrap(), 3);
                    }
                }
                for (row, active, points) in spans {
                    for s in active {
                        let start = verified.bits(points[0], s).unwrap();
                        if name == "inside" && row == 22 && program.roots[s].name == "a" {
                            assert_eq!(start, (false, true));
                            caught.insert(row);
                        }
                        for &p in &points {
                            assert_eq!(
                                verified.bits(p, s).unwrap(),
                                start,
                                "{name} at L{row} slot {s} {p:?}"
                            );
                        }
                    }
                }
            }
            if source == "21/positions" {
                assert_eq!(caught, BTreeSet::from([6, 12, 19, 22]));
            } else if source == "36/detached" {
                assert_eq!(caught, BTreeSet::from([10, 23]));
            }
        });
    }
}
