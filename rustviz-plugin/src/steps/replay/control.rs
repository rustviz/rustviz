//! Check each selected arm against its actual edge and first common
//! successor. Query the unmodified compiler graph for the slot facts
//! at an insertion, including the effects of all other predecessors.
use super::*;
use rustc_mir_dataflow::{
    impls::{EverInitializedPlaces, MaybeUninitializedPlaces},
    move_paths::MoveData,
    Analysis,
};
use std::collections::BTreeMap;

/// A source arm can end on an incoming edge. A tail call can have
/// the join itself as its return target, with no intermediate block.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub(super) enum Cut {
    Before { block: usize, statement: usize },
    Edge { from: usize, to: usize },
}

impl Cut {
    // Only for the two initialization analyses below. Neither has
    // early kills. The successful call edge does carry its return effect.
    fn seek<'tcx, A: Analysis<'tcx>>(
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
                    T::Goto { target: next }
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
    first: usize,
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
                // The switch moved its private integer. The named
                // enum was only read by the discriminant instruction.
                let slot = self.outline.named(local).ok_or(Error::Binding)?;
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
                self.operand(discr, test.span)?.input
            }
        } else {
            let span = self.body[bb].terminator().source_info.span;
            self.operand(discr, span)?.input
        };
        self.open.push(self.turns.len());
        self.visits.push(Visit {
            first: self.path.len(),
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
            let mut witnessed = false;
            for &loc in &self.path[visit.first..visit.after] {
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
                let at = site(self.file, span)?;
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

    // Between the previous public effect and the next one there
    // can be private work, or a change of arm with no public event.
    // An index n means just after n MIR operations on this visit.
    // This is the common bracket, also for loans on a straight path.
    pub(super) fn bracket(&self, g: &Gap, events: &[Event], turns: &[Turn]) -> Check<Bracket> {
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
                first = first.max(visit.first);
                last = last.min(visit.after);
                join = Some(join.map_or(visit.after, |j: usize| j.min(visit.after)));
            }
        }
        if let Some(&next) = self.points.get(g.cut) {
            // A semicolon after a unit tail redirects a simultaneous
            // outward delivery to anonymous unit. No reference or
            // active local receives that delivery.
            let intercept = first == next
                && match events[g.cut].action {
                    Write { target, .. } => {
                        self.outline.vars[target.slot].kind == Kind::UNIT
                            && !g.active.contains(&target.slot)
                    }
                    Return { .. } => self.body.return_ty().is_unit(),
                    _ => false,
                };
            if !intercept {
                last = last.min(next.checked_sub(1).ok_or(Error::Order)?);
            }
        }
        if first > last {
            return Err(Error::Order);
        }
        Ok(Bracket { first, last, join })
    }

    pub(super) fn cuts(&self, h: &History) -> Check<Vec<Cut>> {
        if h.turns.is_empty() {
            return Ok(vec![]);
        }
        h.gaps
            .iter()
            .map(|g| {
                let bracket = self.bracket(g, &h.events, &h.turns)?;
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
            if loc.statement_index != 0 || *prev != body.terminator_loc(prev.block) {
                return Err(Error::Order);
            }
            Ok(Cut::Edge {
                from: prev.block.index(),
                to: loc.block.index(),
            })
        } else {
            Ok(Cut::Before {
                block: loc.block.index(),
                statement: loc.statement_index,
            })
        }
    }
}

/// All compiler points of *one* physical insertion. Each point has
/// its own exact predictions for absence and prior installation, in
/// scope order. A shared instruction joins all its predecessors. A
/// selected edge joins only the prefixes leading to that edge.
struct Frontier {
    points: BTreeMap<Cut, Vec<(bool, bool)>>,
    slots: BTreeMap<Slot, Witnesses>,
}

#[derive(Default)]
struct Witnesses {
    missing: bool,
    seen: bool,
    used: bool,
    installed: bool,
}

/// The compiler joins absence and prior installation. Later uses
/// and installations are obtained independently by following actual
/// consumers of the incoming receipts on the ordinary continuations.
pub(super) fn join<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    program: &lowered::Program,
    proofs: &mut Paths<Proof>,
) -> Check<()> {
    let moves = MoveData::gather_moves(body, tcx, |_| true);
    let mut absent = MaybeUninitializedPlaces::new(tcx, body, &moves)
        .iterate_to_fixpoint(tcx, body, None)
        .into_results_cursor(body);
    let mut prior = EverInitializedPlaces::new(body, &moves)
        .iterate_to_fixpoint(tcx, body, None)
        .into_results_cursor(body);
    let mut visits = BTreeMap::new();
    for path in proofs.iter() {
        let h = &path.value.observed;
        if path.value.cuts.len() != h.gaps.len() {
            return Err(Error::Scope);
        }
        for (g, &cut) in h.gaps.iter().zip(&path.value.cuts) {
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
            let at = frontier
                .points
                .entry(cut)
                .or_insert_with(|| vec![(false, false); g.active.len()]);
            for ((w, a), (missing, prior)) in frontier.slots.values_mut().zip(&g.slots).zip(at) {
                *missing |= !matches!(a.state, State::Full(_));
                *prior |= a.state != State::Empty;
                // Replay has already checked this receipt's last use
                // and this declaration's installations on the walk.
                // For a full value a refused take needs a future use.
                // For an empty fixed slot a refusal needs a future write.
                w.used |= matches!(a.state, State::Full(_)) && a.take == Some(false);
                w.installed |= a.state == State::Empty && !a.assign;
            }
        }
    }
    let roots = program
        .roots
        .iter()
        .map(|r| {
            moves
                .rev_lookup
                .find_local(Local::from_usize(r.local))
                .ok_or(Error::Binding)
        })
        .collect::<Check<Vec<_>>>()?;
    // Check each point against rustc before taking the union that
    // answers the one edit. Seek once even for equal incoming states.
    for (&(first, _), frontier) in &mut visits {
        for (&cut, at) in &frontier.points {
            cut.seek(body, &mut absent)?;
            cut.seek(body, &mut prior)?;
            for ((&slot, w), &expected) in frontier.slots.iter_mut().zip(at) {
                let root = *roots.get(slot).ok_or(Error::Binding)?;
                let missing = absent.get().contains(root);
                let seen = moves.init_path_map[root]
                    .iter()
                    .any(|&i| prior.get().contains(i));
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
                a.read = a.hidden_by.is_none() && !w.missing;
                a.exclusive = a.read && binding.mutable;
                a.take = binding.ty.moves().then_some(a.read && !w.used);
                a.assign = a.hidden_by.is_none() && (binding.mutable || (!w.seen && !w.installed));
            }
        }
    }
    Ok(())
}
