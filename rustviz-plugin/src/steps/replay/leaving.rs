//! An early departure bypasses the lexical join. Distinguish
//! a surviving continuation from an abandoned one using the
//! ordered construction edges recovered on this actual path.
use super::*;

/// The construct closed by an end, read from the instruction's own
/// record. Two ends can share a closing brace, and on one line even
/// the brace of an outer block can have the same byte as the end of
/// an inner one. A position alone never says what was left.
fn closed(outline: &Outline, action: &Action) -> Option<Site> {
    match action {
        Drop {
            cause: Cause::Exit(slot),
            ..
        }
        | Retire { slot } => Some(outline.vars[*slot].scope),
        Drop {
            cause: Cause::Test { completed, .. },
            ..
        } => Some(*completed),
        _ => None,
    }
}

fn leaves(d: &Departure, closed: Site) -> bool {
    d.target.start < closed.start && closed.start <= d.site.start && d.site.end <= closed.end
}

impl Machine<'_, '_> {
    /// An end on the way out happens at the jump, not at the brace
    /// where the same construct would have ended without it.
    pub(super) fn leaving_row(&self, action: &Action) -> Option<usize> {
        let d = self.departure.as_ref()?;
        closed(&self.outline, action)
            .is_some_and(|c| leaves(d, c))
            .then_some(d.site.first)
    }

    pub(super) fn resume_after_arm(&mut self) -> Check<()> {
        let mut used = 0;
        let ordinal = self
            .visits
            .last()
            .filter(|v| v.first == self.path.len())
            .map_or(0, |v| v.ordinal);
        while let Some(&i) = self.open.last() {
            if !self.visits[i].interrupted {
                break;
            }
            let Some(&last) = self.path.last() else {
                return Err(Error::Choices);
            };
            let p = self.program.iteration.as_ref().ok_or(Error::Choices)?;
            let t = &self.turns[i];
            let arm = t.fork.arms[t.arm];
            let last_stmt = self.body[last.block].statements.get(last.statement_index);
            let mut found = false;
            for edge in p.passing(last, ordinal).skip(used) {
                used += 1;
                let Some(site) = self.file.original_site(edge.span) else {
                    continue;
                };
                // The match builder sets the arm-end goto's
                // SourceInfo from the last statement in its block,
                // falling back to the closing brace of the match.
                // The last byte of the arm need not be either.
                let at_end = if matches!(arm.label, Label::Case { .. }) {
                    last_stmt.is_some_and(|s| s.source_info == edge)
                        || (site.end == t.fork.extent.end && site.start + 1 == site.end)
                } else {
                    site == t.fork.extent
                };
                if at_end {
                    found = true;
                    break;
                }
            }
            if !found {
                break;
            }
            self.finish_turns(None)?;
        }
        // A continue has no unit store of its own. Cross it
        // exactly after this instruction and the selected arm,
        // before arriving at a shared suffix or the header.
        if let Some((loc, site)) = self.outline.jump {
            if self.path.last() == Some(&loc)
                && self
                    .program
                    .iteration
                    .as_ref()
                    .is_some_and(|p| p.syntax.continues.contains(&site))
            {
                self.departure_at(site)?;
            }
        }
        Ok(())
    }

    pub(super) fn departure_at(&mut self, site: Site) -> Check<()> {
        let p = self.program.iteration.as_ref().ok_or(Error::Choices)?;
        if self.departure.is_some() {
            return Err(Error::Choices);
        }
        let first = self.events.len();
        self.departure = Some(Departure {
            site,
            target: p.syntax.keyword,
            first,
            end: first,
        });
        while let Some(i) = self.open.pop() {
            let t = &mut self.turns[i];
            let arm = t.fork.arms[t.arm].body.ok_or(Error::Choices)?;
            if arm.start > site.start || site.end > arm.end {
                return Err(Error::Choices);
            }
            self.visits[i].after = self.path.len();
            t.end = first;
        }
        Ok(())
    }

    pub(super) fn complete_departure(&mut self) -> Check<()> {
        let Some(d) = &mut self.departure else {
            return if self.outline.jump.is_none() {
                Ok(())
            } else {
                Err(Error::Choices)
            };
        };
        // The ends of the constructs left by this jump follow it
        // immediately. The first other operation is after the jump.
        let ends: Vec<_> = self.events[d.first..]
            .iter()
            .map_while(|e| closed(&self.outline, &e.action).filter(|&c| leaves(d, c)))
            .collect();
        d.end = d.first + ends.len();
        for (i, t) in self.turns.iter_mut().enumerate() {
            if !(t.fork.extent.start <= d.site.start && d.site.end <= t.fork.extent.end) {
                continue;
            }
            let arm = t.fork.arms[t.arm].body.ok_or(Error::Choices)?;
            // An arm owns what closes inside it. That includes the
            // tested value of an if let, whose scope is the first
            // arm. The tested value of a match outlives every arm.
            t.end = d.first
                + ends
                    .iter()
                    .take_while(|c| arm.start <= c.start && c.end <= arm.end)
                    .count();
            if t.end > d.first {
                self.visits[i].after = self.points[t.end - 1];
            }
        }
        Ok(())
    }
}
