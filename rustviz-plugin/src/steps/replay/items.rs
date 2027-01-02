//! Public effects of the verified iterator instructions. The
//! endpoints are ordinary operands, including their producer dates.
use super::*;

impl<'tcx> Machine<'_, 'tcx> {
    fn input_range<'r>(
        &mut self,
        span: Span,
        operands: impl Iterator<Item = &'r Operand<'tcx>>,
    ) -> Check<()>
    where
        'tcx: 'r,
    {
        let items = self
            .program
            .iteration
            .as_ref()
            .and_then(|p| p.syntax.items)
            .ok_or(Error::Choices)?;
        let site = self.file.original_site(span).ok_or(Error::Source)?;
        if site != items.head {
            return Err(Error::Source);
        }
        let args = operands
            .map(|arg| self.operand(arg, span).map(|v| v.input))
            .collect::<Check<Vec<_>>>()?;
        if args.len() != 2 {
            return Err(Error::Operand);
        }
        self.record(
            site.end,
            site.last,
            Iterate {
                site,
                source: items.source,
                args,
            },
        );
        Ok(())
    }

    pub(super) fn iteration_statement(
        &mut self,
        loc: mir::Location,
        s: &mir::Statement<'tcx>,
    ) -> Check<()> {
        let Some(loop_) = &self.program.iteration else {
            return Ok(());
        };
        let Some(it) = &loop_.items else {
            return Ok(());
        };
        if loc == it.build {
            let S::Assign(a) = &s.kind else {
                return Err(Error::Operand);
            };
            let Rvalue::Aggregate(_, args) = &a.1 else {
                return Err(Error::Operand);
            };
            self.input_range(s.source_info.span, args.iter())?;
        } else if loc == it.copy {
            let slot = self.outline.named(it.binding).ok_or(Error::Binding)?;
            let var = &self.outline.vars[slot];
            let token = token(self.file, s.source_info.span, false)?;
            let id = self.events.len().checked_sub(1).ok_or(Error::Operand)?;
            if !var.entered
                || token != var.token
                || self.named[slot].is_some()
                || !matches!(self.events[id].action, Next { site } if Some(site)==loop_.syntax.test)
                || !self
                    .turns
                    .last()
                    .is_some_and(|t| t.arm == 0 && t.input == Input::From(id))
            {
                return Err(Error::Binding);
            }
            let block = var.scope;
            let receipt = self.record(
                block.start + 1,
                block.first,
                Write {
                    target: Place { slot, token },
                    input: Input::From(id),
                },
            );
            self.named[slot] = Some(receipt);
        }
        Ok(())
    }

    pub(super) fn iteration_call(
        &mut self,
        loc: mir::Location,
        t: &mir::Terminator<'tcx>,
    ) -> Check<Option<BasicBlock>> {
        let Some(it) = self
            .program
            .iteration
            .as_ref()
            .and_then(|p| p.items.as_ref())
        else {
            return Ok(None);
        };
        let T::Call {
            args,
            target: Some(to),
            ..
        } = &t.kind
        else {
            return Ok(None);
        };
        let span = t.source_info.span;
        if loc == it.build {
            self.input_range(span, args.iter().map(|arg| &arg.node))?;
        } else if loc == it.next {
            let site = self.file.original_site(span).ok_or(Error::Source)?;
            self.record(site.end, site.last, Next { site });
        } else if loc != it.into {
            return Ok(None);
        }
        Ok(Some(*to))
    }

    // Compare the complete private storage word on this selected
    // walk. A continue and a completed body both close the item.
    // An exit closes the iterator as well. No item opens on None.
    pub(super) fn item_storage(&self, start: usize, again: bool) -> Check<()> {
        let Some(it) = self
            .program
            .iteration
            .as_ref()
            .and_then(|p| p.items.as_ref())
        else {
            return Ok(());
        };
        let b = self.body;
        let T::Call {
            args, destination, ..
        } = &b[it.into.block].terminator().kind
        else {
            return Err(Error::Operand);
        };
        let Operand::Move(range) = args[0].node else {
            return Err(Error::Operand);
        };
        let saved = destination.local;
        let bb = it.next.block;
        let T::Call {
            destination: option,
            ..
        } = b[bb].terminator().kind
        else {
            return Err(Error::Operand);
        };
        let S::StorageLive(unit) = b[bb].statements[0].kind else {
            return Err(Error::Operand);
        };
        let mut wanted = Vec::new();
        if start == 0 {
            if !again {
                return Err(Error::Choices);
            }
            wanted.extend([
                (true, saved),
                (true, range.local),
                (false, range.local),
                (true, it.iterator),
            ]);
        } else {
            let Some(first) = self.turns.first() else {
                return Err(Error::Choices);
            };
            let arg = it.reservation.1;
            let base = it.direct.1;
            wanted.extend([
                (true, unit),
                (true, option.local),
                (true, arg),
                (true, base),
                (false, arg),
            ]);
            if first.arm == 0 {
                wanted.extend([(true, it.binding), (false, it.binding)]);
            } else if again {
                return Err(Error::Choices);
            }
            wanted.extend([(false, base), (false, option.local), (false, unit)]);
            if !again {
                wanted.extend([(false, it.iterator), (false, saved)]);
            }
        }
        let actual = self.path[start..]
            .iter()
            .filter_map(|loc| {
                let s = b[loc.block].statements.get(loc.statement_index)?;
                match s.kind {
                    S::StorageLive(l) => Some((true, l)),
                    S::StorageDead(l) => Some((false, l)),
                    _ => None,
                }
            })
            .filter(|(_, l)| it.private.contains(l) || *l == it.binding);
        if !actual.eq(wanted) {
            return Err(Error::Scope);
        }
        Ok(())
    }
}
