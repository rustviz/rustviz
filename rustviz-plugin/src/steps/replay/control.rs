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
    pub(super) fn depart(
        &mut self,
        bb: BasicBlock,
        discr: &Operand<'tcx>,
        targets: &mir::SwitchTargets,
    ) -> Check<BasicBlock> {
        let (edge, fork) = self.outline.tests.pop_front().ok_or(Error::Choices)?;
        let switch = self.program.switches.get(&bb).ok_or(Error::Choices)?;
        let next = switch.target(targets, edge).ok_or(Error::Choices)?;
        let input = if let Some(test) = &switch.matching {
            if let Some(local) = test.tag {
                // The switch moved its private integer. The
                // discriminant read leaves the enum itself in place.
                if let Some(slot) = self.outline.named(local) {
                    let receipt = self.named[slot].ok_or(Error::Ownership)?;
                    let token = token(self.file, test.span, false)?;
                    let source = Place { slot, token };
                    let id = self.record(
                        token.end,
                        token.first,
                        Read {
                            source,
                            receipt,
                            mode: Mode::Discriminant,
                        },
                    );
                    Input::From(id)
                } else {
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
                    if !test.span.at_least_rust_2024()
                        || !result.marked_result()
                        || local == mir::RETURN_PLACE
                        || id + 1 != self.events.len()
                        || site(self.file, test.span)? != fork.test
                        || path.start < fork.test.start
                        || path.end > fork.test.end
                        || self.parts[id] != fork.test.end
                        || self.tested.insert(local, self.turns.len()).is_some()
                    {
                        return Err(Error::Choices);
                    }
                    // The call itself completed at the end of its
                    // argument list. Dispatch waits for all grouping.
                    Input::From(id)
                }
            } else {
                self.operand(discr, test.span)?.input
            }
        } else {
            let span = self.body[bb].terminator().source_info.span;
            self.operand(discr, span)?.input
        };
        self.open.push(self.turns.len());
        let candidate = self.body[next].statements.is_empty()
            && matches!(self.body[next].terminator().kind, T::FalseEdge { .. });
        self.visits.push(Visit {
            first: self.path.len(),
            entry: self.path.len() + usize::from(candidate),
            after: 0,
            join: switch.join,
        });
        self.turns.push(Turn {
            fork,
            input,
            arm: edge.arm,
            start: self.events.len(),
            end: 0,
        });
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
            let arm = turn.fork.arms[turn.arm];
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
            for (j, &loc) in self.path[visit.first..visit.after].iter().enumerate() {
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
                if boundary.is_some_and(|p| (visit.first + j < p) != (turn.arm == 0)) {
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

    // A choice can end in a shared coercion of the entire result.
    // The arms have delivered their values to the first common local.
    // A declaration permits just shared reborrows. A separate
    // assignment must end with the move out of anonymous storage.
    // In both cases retain the physical join and actual write
    // point even when one public delivery covers the whole chain.
    pub(super) fn delivery(
        &mut self,
        dst: Local,
        receipt: Id,
        assignment: Option<Site>,
    ) -> Check<()> {
        let Some(pair) = &self.program.pair else {
            return if assignment.is_none() {
                Ok(())
            } else {
                Err(Error::Destination)
            };
        };
        if assignment.is_some() != self.outline.vars[pair.holder].uninitialized {
            return Err(Error::Destination);
        }
        // The final local is the call argument, after the delivery.
        let &[first, ref common @ .., _] = pair.joint.as_slice() else {
            return Err(Error::Destination);
        };
        if first == dst {
            return if assignment.is_none() && common.is_empty() {
                Ok(())
            } else {
                Err(Error::Destination)
            };
        }
        let [visit] = self.visits.as_slice() else {
            return Err(Error::Choices);
        };
        let [turn] = self.turns.as_mut_slice() else {
            return Err(Error::Choices);
        };
        let e = &self.events[receipt];
        let Write {
            target,
            input: Input::From(issue),
        } = e.action
        else {
            return Err(Error::Destination);
        };
        if target.slot != pair.holder
            || e.arm_value.is_none()
            || self.named[pair.holder].is_some()
            || turn.end != receipt
            || issue + 1 != receipt
            || !matches!(self.events[issue].action, Borrow { .. })
            || self.points[issue] > visit.after
            || !self.open.is_empty()
        {
            return Err(Error::Order);
        }
        let mut from = first;
        let mut suffix = common.iter();
        let mut pending = assignment;
        // A plain if can close its anonymous bool here. No
        // named slot or carrier may be closed in the interval.
        let mut condition = visit.first.checked_sub(1).and_then(|i| {
            let bb = self.path[i].block;
            if let T::SwitchInt {
                discr: Operand::Move(p),
                ..
            } = self.body[bb].terminator().kind
            {
                p.as_local().filter(|&l| {
                    self.outline.named(l).is_none() && self.body.local_decls[l].ty.is_bool()
                })
            } else {
                None
            }
        });
        for loc in self
            .path
            .get(visit.after..self.points[receipt])
            .ok_or(Error::Order)?
        {
            let stmt = self.body[loc.block]
                .statements
                .get(loc.statement_index)
                .ok_or(Error::Destination)?;
            if let S::StorageDead(l) = stmt.kind {
                if assignment.is_some() && condition.take() == Some(l) {
                    continue;
                }
                return Err(Error::Destination);
            }
            let S::Assign(a) = &stmt.kind else {
                return Err(Error::Destination);
            };
            let next = a.0.as_local().ok_or(Error::Destination)?;
            if Some(&next) != suffix.next() {
                return Err(Error::Destination);
            }
            if next == dst && pending.is_some() {
                let Rvalue::Use(Operand::Move(p)) = a.1 else {
                    return Err(Error::Destination);
                };
                if p.as_local() != Some(from)
                    || Some(site(self.file, stmt.source_info.span)?) != pending.take()
                {
                    return Err(Error::Destination);
                }
            } else {
                let Rvalue::Ref(_, mir::BorrowKind::Shared, p) = a.1 else {
                    return Err(Error::Destination);
                };
                if p.local != from || !matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref])
                {
                    return Err(Error::Destination);
                }
            }
            from = next;
        }
        if from != dst || pending.is_some() || suffix.next().is_some() {
            return Err(Error::Destination);
        }
        turn.end = receipt + 1;
        Ok(())
    }

    // A selected parameter can reach _0 through a reborrow of
    // the whole match. The public return still belongs to the arm.
    // Keep the physical join and the location of every assignment.
    pub(super) fn return_from_arm(&mut self, id: Id, leaf: Site) -> Check<()> {
        let Return {
            input: Input::From(read),
        } = self.events[id].action
        else {
            return Ok(());
        };
        let Read {
            source,
            mode: Mode::Copy,
            ..
        } = self.events[read].action
        else {
            return Ok(());
        };
        for (turn, visit) in self.turns.iter_mut().zip(&self.visits) {
            if turn.end != id
                || turn.start > read
                || !turn.fork.arms[turn.arm]
                    .body
                    .is_some_and(|s| s.start <= leaf.start && leaf.end <= s.end)
            {
                continue;
            }
            if read + 1 != id
                || self.points[read] <= visit.first
                || self.points[read] > visit.after
                || visit.after >= self.points[id]
                || source.slot >= self.body.arg_count
            {
                return Err(Error::Order);
            }
            let mut from = Local::from_usize(source.slot + 1);
            for &loc in &self.path[self.points[read] - 1..self.points[id]] {
                let block = &self.body[loc.block];
                let Some(stmt) = block.statements.get(loc.statement_index) else {
                    if matches!(block.terminator().kind, T::Goto { .. }) {
                        continue;
                    }
                    return Err(Error::Order);
                };
                let S::Assign(a) = &stmt.kind else {
                    return Err(Error::Destination);
                };
                let Rvalue::Ref(_, mir::BorrowKind::Shared, p) = a.1 else {
                    return Err(Error::Destination);
                };
                if p.local != from || !matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref])
                {
                    return Err(Error::Destination);
                }
                from = a.0.as_local().ok_or(Error::Destination)?;
                if self.outline.named(from).is_some() {
                    return Err(Error::Destination);
                }
            }
            if from != mir::RETURN_PLACE {
                return Err(Error::Destination);
            }
            turn.end = id + 1;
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
        let mut first = g.cut.checked_sub(1).map_or(0, |k| self.points[k]);
        let mut last = self.path.len().checked_sub(1).ok_or(Error::Order)?;
        let mut join = None;
        for (turn, visit) in turns.iter().zip(&self.visits) {
            if g.first > turn.fork.extent.last {
                first = first.max(visit.after);
            } else if g.last <= turn.fork.test.last {
                last = last.min(visit.first.checked_sub(1).ok_or(Error::Order)?);
            } else if turn.fork.arms[turn.arm]
                .body
                .is_some_and(|arm| arm.first < g.first && g.last <= arm.last)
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
                if v.scope.last < g.first {
                    first = first.max(dead);
                } else if g.last <= v.scope.last {
                    last = last.min(dead - 1);
                } else {
                    return Err(Error::Scope);
                }
            }
        }
        // A private pointer can die before a reborrow's last use.
        // Its death has no mark but constrains the cut just as a
        // named base does. Use the actual StorageDead on this walk.
        for (&after, &original) in &loans.private_ends {
            let end = self.outline.completion(original);
            if end.last < g.first {
                first = first.max(after);
            } else if g.last <= end.last {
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
                        || v.token.first >= g.first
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
        if h.turns.is_empty() {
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
}

struct Frontier {
    points: BTreeMap<Cut, Selected>,
    slots: BTreeMap<Slot, Witnesses>,
}

#[derive(Default)]
struct Witnesses {
    missing: bool,
    seen: bool,
    used: bool,
    installed: bool,
    invalid: bool,
    // Normally the same written suppliers on every arrival,
    // though the local event numbers can differ. For two fresh
    // suppliers we check each case first, then take the union.
    holders: Option<Vec<Held>>,
    // Additional holders can differ by arrival. Their uses are
    // established on that walk before asking for a common edit.
    enclosed: Vec<Held>,
}

#[derive(PartialEq, Eq)]
struct Held {
    issue: Site,
    access: Access,
    by: Keeping,
}

#[derive(PartialEq, Eq)]
enum Keeping {
    Named(Slot),
    Waiting { argument: Site, call: Site },
}

// On either arm the only possible demand is from the store
// to the common read of the fresh address. Check the owner as
// well as the identity of the actual installation on that arm.
struct Fresh {
    owner: Slot,
    saved: Id,
    read: Id,
    demand: Demand,
}

impl Fresh {
    fn on(pair: &lowered::Pair, h: &History, arm: usize) -> Check<Self> {
        let [t] = h.turns.as_slice() else {
            return Err(Error::Choices);
        };
        if t.arm != arm || arm >= 2 || h.shared.loans.len() != 1 || h.shared.references.len() != 1 {
            return Err(Error::Choices);
        }
        let (&issue, loan) = h.shared.loans.first_key_value().ok_or(Error::Ownership)?;
        let (&saved, r) = h
            .shared
            .references
            .first_key_value()
            .ok_or(Error::Ownership)?;
        let reads_holder = |e: &Event| {
            matches!(e.action, Read { source, receipt, .. }
                if source.slot == pair.holder && receipt == saved)
        };
        let read = h
            .events
            .iter()
            .position(reads_holder)
            .ok_or(Error::Ownership)?;
        if loan.owner != pair.owners[arm]
            || r.slot != pair.holder
            || r.origin != Origin::Issue(issue)
            || t.start > issue
            || issue >= saved
            || saved >= t.end
            || t.end > read
        {
            return Err(Error::Ownership);
        }
        Ok(Self {
            owner: loan.owner,
            saved,
            read,
            demand: Demand {
                issue,
                by: Holder::Named {
                    slot: r.slot,
                    receipt: saved,
                },
            },
        })
    }

    fn check(&self, g: &Gap) -> Check<()> {
        let expected =
            (self.saved < g.cut && g.cut <= self.read).then_some((self.owner, &self.demand));
        let actual = g
            .active
            .iter()
            .zip(&g.slots)
            .flat_map(|(&s, a)| a.demands.iter().map(move |d| (s, d)));
        if actual.eq(expected) {
            Ok(())
        } else {
            Err(Error::Ownership)
        }
    }
}

impl Witnesses {
    fn holds(&mut self, h: &History, a: &Answer, fresh: bool) -> Check<()> {
        self.invalid |= a.invalid.is_some();
        let mut all = Vec::new();
        for d in &a.demands {
            let Borrow {
                source,
                access,
                receipt,
            } = h.events[d.issue].action
            else {
                return Err(Error::Operand);
            };
            let enclosed = h
                .shared
                .enclosed
                .values()
                .any(|held| held.by == d.by && held.issues.contains(&d.issue));
            let by = match d.by {
                Holder::Contribution { operand, build } => {
                    let Build { ref shape, .. } = h.events[build].action else {
                        return Err(Error::Operand);
                    };
                    if !enclosed {
                        return Err(Error::Ownership);
                    }
                    let argument = match h.events[operand].action {
                        Read { source, .. } | Borrow { source, .. } => source.token,
                        Call { path, .. } => path,
                        Build { site, .. } | Lend { site, .. } => site,
                        _ => return Err(Error::Operand),
                    };
                    Keeping::Waiting {
                        argument,
                        call: shape.head,
                    }
                }
                Holder::Storage { .. } | Holder::Element { .. } => return Err(Error::Ownership),
                Holder::Named { slot, receipt } => {
                    if !enclosed
                        && !matches!(h.shared.references.get(&receipt),
                        Some(r) if r.slot == slot && h.shared.obligations(r.origin).contains(&d.issue))
                    {
                        return Err(Error::Ownership);
                    }
                    Keeping::Named(slot)
                }
                Holder::Argument { operand, call } => {
                    let Call { path, .. } = h.events[call].action else {
                        return Err(Error::Operand);
                    };
                    if !enclosed
                        && !h.shared.arguments.get(&operand).is_some_and(|w| {
                            w.call == call && h.shared.kept(w).any(|k| k == d.issue)
                        })
                    {
                        return Err(Error::Ownership);
                    }
                    let argument = match h.events[operand].action {
                        Borrow { source, .. } | Read { source, .. } => source.token,
                        Call { path, .. } => path,
                        Build { site, .. } | Lend { site, .. } => site,
                        _ => return Err(Error::Operand),
                    };
                    Keeping::Waiting {
                        argument,
                        call: path,
                    }
                }
            };
            if a.state != State::Full(receipt)
                || !h
                    .shared
                    .loans
                    .get(&d.issue)
                    .is_some_and(|loan| loan.owner == source.slot && loan.receipt == receipt)
            {
                return Err(Error::Ownership);
            }
            let holder = Held {
                issue: source.token,
                access,
                by,
            };
            if enclosed {
                self.enclosed.push(holder)
            } else {
                all.push(holder)
            }
        }
        if fresh {
            self.holders.get_or_insert_with(Vec::new).extend(all);
        } else if let Some(expected) = &self.holders {
            if *expected != all {
                return Err(Error::Choices);
            }
        } else {
            self.holders = Some(all);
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
        let fresh = program
            .pair
            .as_ref()
            .map(|pair| Fresh::on(pair, h, i))
            .transpose()?;
        for (g, &cut) in h.gaps.iter().zip(&path.value.cuts) {
            if let Some(f) = &fresh {
                f.check(g)?;
            }
            let frontier = visits.entry((g.first, g.last)).or_insert_with(|| Frontier {
                points: BTreeMap::new(),
                slots: g
                    .active
                    .iter()
                    .map(|&s| (s, Witnesses::default()))
                    .collect(),
            });
            if g.active.len() != g.slots.len() || !g.active.iter().eq(frontier.slots.keys()) {
                return Err(Error::Scope);
            }
            let at = frontier.points.entry(cut).or_insert_with(|| Selected {
                ways: 0,
                bits: vec![(false, false); g.active.len()],
            });
            if at.ways & way != 0 {
                return Err(Error::Scope);
            }
            at.ways |= way;
            for ((w, a), (missing, prior)) in
                frontier.slots.values_mut().zip(&g.slots).zip(&mut at.bits)
            {
                *missing |= !matches!(a.state, State::Full(_));
                *prior |= a.state != State::Empty;
                // Replay has already checked this receipt's last use
                // and this declaration's installations on the walk.
                // For a full, unborrowed value only a future use
                // prevents a take. The waiting inputs are checked
                // separately and themselves prevent a take.
                w.holds(h, a, fresh.is_some())?;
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
            for ((&slot, w), &expected) in frontier.slots.iter_mut().zip(&at.bits) {
                let (missing, seen) = facts.bits(cut, slot)?;
                if expected != (missing, seen) {
                    return Err(Error::Joined {
                        gap: first,
                        slot,
                        reason: "availability or prior installation",
                    });
                }
                w.missing |= missing;
                w.seen |= seen;
            }
        }
    }
    for proof in proofs.values_mut() {
        for g in &mut proof.observed.gaps {
            let slots = &visits[&(g.first, g.last)].slots;
            for (&slot, a) in g.active.iter().zip(&mut g.slots) {
                let w = &slots[&slot];
                let binding = &program.roots[slot];
                let held = w.holders.as_ref().ok_or(Error::Scope)?;
                let free = held.is_empty() && w.enclosed.is_empty();
                let locked = held
                    .iter()
                    .chain(&w.enclosed)
                    .any(|x| x.access.kind == BorrowKind::Mutable);
                a.read = a.hidden_by.is_none() && !w.missing && !locked && !w.invalid;
                a.exclusive = a.read && binding.mutable && free;
                a.take = binding.ty.moves().then_some(a.read && free && !w.used);
                a.assign = a.hidden_by.is_none()
                    && held.iter().chain(&w.enclosed).all(|x| x.access.through)
                    && (binding.mutable || (!w.seen && !w.installed));
                if let Some(t) = &mut a.through {
                    t.read = a.read;
                    t.write = a.read && free;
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
                            let (&dead, &date) = loans.private_ends.first_key_value().unwrap();
                            assert_eq!(loans.private_ends.len(), 1);
                            let at = site(&file, b.source_info(m.path[dead - 1]).span).unwrap();
                            assert_eq!(at, date);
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
