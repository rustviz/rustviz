//! An early departure bypasses the lexical join. Distinguish
//! a surviving continuation from an abandoned one using the
//! ordered construction edges recovered on this actual path.
use super::*;

impl Machine<'_, '_> {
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
        let p = self.program.iteration.as_ref().ok_or(Error::Choices)?;
        d.end = d.first + self.parts[d.first..].partition_point(|&at| p.syntax.in_body(at));
        // A lexical position equal to the end of a block belongs
        // *after* its local closes. A tested input can be the next
        // thing dropped on that same departure.
        let includes_input = |k: usize, i: usize, scope: Site| {
            self.events.get(k).is_some_and(|e| {
                matches!(e.action,
                    Drop { cause: Cause::Test { turn, completed }, .. }
                    if turn == i && completed == scope
                )
            })
        };
        if p.syntax.test.is_some() && includes_input(d.end, 0, p.syntax.body) {
            d.end += 1;
        }
        for (i, t) in self.turns.iter_mut().enumerate() {
            if !(t.fork.extent.start <= d.site.start && d.site.end <= t.fork.extent.end) {
                continue;
            }
            let arm = t.fork.arms[t.arm].body.ok_or(Error::Choices)?;
            t.end = d.first + self.parts[d.first..d.end].partition_point(|&at| at < arm.end);
            if t.end < d.end
                && matches!(t.fork.arms[0].label, Label::Let { .. })
                && includes_input(t.end, i, arm)
            {
                t.end += 1;
            }
            if t.end > d.first {
                self.visits[i].after = self.points[t.end - 1];
            }
        }
        Ok(())
    }
}
