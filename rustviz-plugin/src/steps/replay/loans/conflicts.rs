//! Ask whether the existing issue could be extended by one more
//! use of a receipt. Start at each actual reserve, even if the
//! unedited function no longer requires the loan there.
use super::*;

impl Walk<'_, '_> {
    fn first_conflict(
        &self,
        h: &History,
        k: Id,
        loan: &Loan,
        end: usize,
    ) -> Check<Option<(usize, Loss)>> {
        use mir::{BorrowKind as B, MutBorrowKind as M};
        let set = &self.facts.borrow_set;
        let actual = |id: Id| {
            let loc = self.path[self.points[id] - 1];
            set.location_map().get(&loc).ok_or(bad(id, "missing issue"))
        };
        let owner = loan.owner;
        let a = &self.outline.vars[owner];
        let original = actual(k)?;
        let exclusive = matches!(original.kind(), B::Mut { .. });
        if original.borrowed_place().local != a.local {
            return Err(bad(k, "wrong loan base"));
        }
        for j in k + 1..end {
            let why = match h.events[j].action {
                Borrow { source, .. } if source.slot == owner => {
                    let next = actual(j)?;
                    if next.borrowed_place().local != a.local {
                        return Err(bad(j, "wrong later base"));
                    }
                    match next.kind() {
                        B::Mut { kind: M::Default } => Loss::Borrow(j),
                        B::Mut {
                            kind: M::TwoPhaseBorrow,
                        } if exclusive => Loss::Reservation(j),
                        B::Shared if exclusive => Loss::SharedBorrow(j),
                        B::Shared
                        | B::Mut {
                            kind: M::TwoPhaseBorrow,
                        } => continue,
                        _ => return Err(bad(j, "unsupported later kind")),
                    }
                }
                Call { .. } => {
                    let loc = self.path[self.points[j] - 1];
                    if !set.activation_map().get(&loc).is_some_and(|at| {
                        at.iter().any(|&l| set[l].borrowed_place().local == a.local)
                    }) {
                        continue;
                    }
                    Loss::Activation(j)
                }
                Read {
                    source, ref mode, ..
                } if source.slot == owner => match mode {
                    Mode::Move => Loss::Move(j),
                    Mode::Copy | Mode::Share if exclusive => Loss::Read(j),
                    Mode::Copy | Mode::Share => continue,
                    Mode::Update if !exclusive => continue,
                    Mode::Update => {
                        // An exclusive extension conflicts at this
                        // read. The update has its mark at the store.
                        let write = h.events.get(j + 2).ok_or(bad(j, "update without store"))?;
                        if !matches!(write.action,Write{target,input:Input::Computed(c),..} if c==j+1 && target==source)
                        {
                            return Err(bad(j, "unpaired update"));
                        }
                        Loss::Update(j + 2)
                    }
                },
                Load {
                    source, implicit, ..
                } if source.slot == owner && exclusive => {
                    if implicit {
                        if !matches!(h.events.get(j+2).map(|e| &e.action),
                            Some(Store{target,input:Input::Computed(c),..}) if *c==j+1 && *target==source)
                        {
                            return Err(bad(j, "unpaired indirect update"));
                        }
                        Loss::Update(j + 2)
                    } else {
                        Loss::Read(j)
                    }
                }
                DropThrough { target, receipt } if target.slot == owner => {
                    let point = self.points[j] - 1;
                    let loc = self.path[point];
                    let block = &self.facts.body[loc.block];
                    if receipt != loan.receipt
                        || loc.statement_index != block.statements.len()
                        || !matches!(block.terminator().kind,mir::TerminatorKind::Drop{place,replace:true,..}
                           if place==original.borrowed_place())
                    {
                        return Err(bad(point, "wrong indirect replacement"));
                    }
                    Loss::Replace(j)
                }
                Store { target, .. } if target.slot == owner => Loss::Replace(j),
                Drop {
                    value: old,
                    cause: Cause::Replace(s),
                } if s == owner => {
                    let at = self.points[j] - 1;
                    let loc = self.path[at];
                    let block = &self.facts.body[loc.block];
                    if old != loan.receipt
                        || loc.statement_index != block.statements.len()
                        || !matches!(block.terminator().kind, mir::TerminatorKind::Drop{place,replace:true,..}
                            if place.as_local()==Some(a.local))
                    {
                        return Err(bad(at, "missing first conflict at replacing drop"));
                    }
                    Loss::Replace(j)
                }
                Write { target, .. } if target.slot == owner => {
                    if a.kind.needs_drop() {
                        return Err(bad(j, "write without replacing live value"));
                    }
                    Loss::Replace(j)
                }
                _ => continue,
            };
            return Ok(Some((self.points[j], why)));
        }
        // StorageDead(r) can kill a restriction on *r without
        // invalidating a child. A loan of an owned x ends with x.
        if original.borrowed_place().projection.is_empty() && !a.kind.is_reference() {
            if let Some(&dead) = self.dead.get(&a.local) {
                if dead <= self.points[k] {
                    return Err(bad(k, "storage ends before issue"));
                }
                return Ok(Some((dead, Loss::Close(owner))));
            }
            if a.scope != self.outline.block {
                return Err(bad(k, "missing storage end"));
            }
        }
        Ok(None)
    }

    pub(super) fn losses(&self, h: &mut History) -> Check<()> {
        let vars = &self.outline.vars;
        let mut closed = vec![h.events.len(); vars.len()];
        for close in &h.closes {
            for &s in &close.slots {
                closed[s] = close.cut
            }
        }
        let mut first = BTreeMap::new();
        for (&k, loan) in &h.shared.loans {
            if let Some(hit) = self.first_conflict(h, k, loan, closed[loan.owner])? {
                first.insert(k, hit);
            }
        }
        // The regions traced from the actual supplier determine
        // which issues this receipt would have to lengthen. A moved
        // receipt cannot be extended from its original slot.
        for (&id, value) in &mut h.shared.references {
            let slot = value.slot;
            if !matches!(value.origin, Origin::Issue(_)) || h.exit[slot] != State::Full(id) {
                continue;
            }
            let var = &vars[slot];
            let carrier = self
                .carriers
                .get(&var.local)
                .ok_or(bad(id, "reference supplier"))?;
            if carrier.receipt != Some(id) {
                return Err(bad(id, "wrong reaching reference"));
            }
            let end = self.dead.get(&var.local).copied().unwrap_or(usize::MAX);
            let mut earliest: Option<(usize, Id, Loss)> = None;
            for index in carrier.trail.iter().rev() {
                let Some(&issue) = self.issued.get(index) else {
                    continue;
                };
                let Some(&(point, cause)) = first.get(&issue) else {
                    continue;
                };
                if let Loss::Close(s) = cause {
                    if vars[s].scope.end >= var.scope.end {
                        continue;
                    }
                    if point >= end {
                        return Err(bad(id, "reversed storage ends"));
                    }
                } else if point >= end {
                    continue;
                }
                if earliest.is_none_or(|(at, ..)| point < at) {
                    earliest = Some((point, issue, cause))
                }
            }
            if let Some((_, issue, cause)) = earliest {
                value.obstruct(issue, cause)
            }
        }
        Ok(())
    }
}
