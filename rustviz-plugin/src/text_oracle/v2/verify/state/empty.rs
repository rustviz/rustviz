//! A line leaving a break dot can be an artifact of a different
//! exit on the next row. Check the move and both actual paths
//! while the storage for this particular binding is still live.
use super::*;
use crate::row_space::RowOf;

impl<'tcx> State<'_, 'tcx> {
    fn empty_path(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        local: Local,
        from: Location,
        end: Location,
    ) -> Option<Vec<Location>> {
        let path = c.run_through(from);
        let &last = path.get(&end)?;
        let paths = self.field_paths(Place::from(local))?;
        if last <= 0 || paths.is_empty() {
            return None;
        }
        let mut observed = Vec::new();
        for (at, step) in path {
            if !(0..=last).contains(&step) {
                continue;
            }
            self.seek(at, false);
            self.dead.seek_before_primary_effect(at);
            if self.dead.get().contains(local)
                || !paths
                    .iter()
                    .all(|&k| !self.init.get().contains(k) && self.uninit.get().contains(k))
            {
                return None;
            }
            observed.push(at);
        }
        Some(observed)
    }

    fn empty_after_break(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        jump: &Proven,
        proofs: &[Proven],
    ) -> Option<((usize, usize), String)> {
        let Fact::StorageEnd {
            place,
            parameter: false,
            ..
        } = jump.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(exit)) = jump.domain.witness else {
            return None;
        };
        let origin = jump.execution.jump_origin?;
        let (test, yes) = jump.arm()?;
        let (branch, written) = match jump.cue()? {
            Cue::ExitBranch {
                branch, written, ..
            } => (*branch, written),
            _ => return None,
        };
        let local = place.id.local;
        if !place.id.projection.is_empty() || c.shadowed.contains(&local) {
            return None;
        }
        c.check_exit_branch((test, yes), branch, written, exit)?;
        let TerminatorKind::SwitchInt { targets, .. } = c.term(test)? else {
            return None;
        };
        let no = targets.target_for_value(0).start_location();
        if no == yes
            || targets.target_for_value(1).start_location() != yes
            || !c.real_edge(test, no)
            || !c.real_edge(test, yes)
        {
            return None;
        }
        let mut moved = None;
        let mut completed = None;
        let mut failed = None;
        for q in proofs {
            let MarkWitness::Point(Cut::At(at)) = q.domain.witness else {
                continue;
            };
            if q.domain.body != jump.domain.body {
                continue;
            }
            match q.fact() {
                Fact::Consumed { source, .. } if source.id == place.id => {
                    if moved.replace(at).is_some() {
                        return None;
                    }
                }
                Fact::StorageEnd {
                    place: owner,
                    parameter: false,
                    ..
                } if owner == place
                    && q.arm() == Some((test, no))
                    && matches!(
                        q.execution.chain_step,
                        Some(ChainStep::LeftAfterMove(_) | ChainStep::LeftOnFalse(..))
                    ) =>
                {
                    if completed.replace(at).is_some() {
                        return None;
                    }
                }
                Fact::Drop { place: owner, .. }
                    if owner == place
                        && matches!(q.execution.chain_step, Some(ChainStep::Failed)) =>
                {
                    if failed.replace(at).is_some() {
                        return None;
                    }
                }
                _ => {}
            }
        }
        let (moved, end, failed) = (moved?, completed?, failed?);
        c.chain_tail(local, failed, &[exit, end])?;
        c.run(moved, test)?;
        c.run(yes, origin)?;
        c.run(origin, exit)?;
        c.run(no, end)?;
        self.empty_path(c, local, moved.successor_within_block(), test)?;
        let outgoing = self.empty_path(c, local, yes, exit)?;
        let returning = self.empty_path(c, local, no, end)?;
        let row = |at| {
            let span = c.mir.source_info(at).span;
            if span.is_dummy() || span.from_expansion() {
                return None;
            }
            Some(c.tcx.row_of(span).0)
        };
        let start = row(origin)?;
        let stop = row(end)?;
        if row(test) != Some(start) || row(moved)? >= start || row(exit) != Some(stop) {
            return None;
        }
        let next = returning
            .iter()
            .filter_map(|&p| row(p))
            .filter(|&r| r > start && r <= stop)
            .min()?;
        c.rows.get(&next)?;
        Some(((start,next),format!("; {local:?} moved at {moved:?}, empty before {test:?} and through the break {outgoing:?} and fallthrough {returning:?}, earlier drop only at {failed:?}")))
    }

    pub(in super::super) fn empty_continuations(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        out: &mut [Proven],
    ) {
        for i in 0..out.len() {
            if out[i].execution.jump_origin.is_none() {
                continue;
            }
            if let Some((rows, proof)) = self.empty_after_break(c, &out[i], out) {
                out[i].execution.empty_after_break = Some(rows);
                out[i].evidence.push_str(&proof);
            }
        }
    }
}
