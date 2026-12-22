//! An incoming edge can carry an intact value while the entry it reaches
//! also admits a move from an earlier test. Ask for the permission at the
//! entry, after checking the preceding test and both inputs to the merge.
use super::*;

impl<'tcx> State<'_, 'tcx> {
    pub(super) fn fallthrough(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        r: &Request,
        n: Node<'_, '_>,
        slot: &PlaceId,
        branch: &hir::Expr<'_>,
        index: usize,
    ) -> Option<(Fact, MarkWitness, String, bool)> {
        if index == 0 || n.attribute("data-rv-state")? != "full_privilege" {
            return None;
        }
        let (test, entry) = match &r.domain.witness {
            MarkWitness::DrawnSpan { to, arms, .. } => {
                let [Cut::OnEdge(a, b)] = to.as_slice() else {
                    return None;
                };
                if !arms.iter().any(|edges| edges.contains(&(*a, *b, true))) {
                    return None;
                }
                (*a, *b)
            }
            MarkWitness::Edge(a, b) => (*a, *b),
            _ => return None,
        };
        if !matches!(c.term(test), Some(TerminatorKind::SwitchInt { .. }))
            || !c.real_edge(test, entry)
            || c.prev.get(&entry)?.len() < 2
        {
            return None;
        }
        let (head, guards, end) = match branch.kind {
            ExprKind::Match(scrutinee, arms, hir::MatchSource::Normal) => {
                let arm = arms.get(index)?;
                if arm.guard.is_some() {
                    return None;
                }
                let guards = arms[..index]
                    .iter()
                    .filter_map(|a| a.guard.map(|g| g.span))
                    .collect::<Vec<_>>();
                (scrutinee.span, guards, arm.pat.span)
            }
            ExprKind::If(cond, _, Some(other))
                if index == 1
                    && matches!(cond.kind,ExprKind::Binary(op, ..) if op.node==hir::BinOpKind::And) =>
            {
                (cond.span, vec![cond.span], other.span)
            }
            _ => return None,
        };
        let switch = c.mir.source_info(test).span;
        // Match switches carry the span from the match keyword to
        // the end of its scrutinee. Condition switches carry the
        // particular operand instead.
        let selected_head = match branch.kind {
            ExprKind::Match(..) => {
                switch.lo() == branch.span.lo() && switch.hi() == head.hi() && switch.contains(head)
            }
            _ => head.contains(switch),
        };
        if guards.is_empty()
            || switch.is_dummy()
            || switch.from_expansion()
            || !selected_head
            || end.from_expansion()
            || end.is_dummy()
        {
            return None;
        }
        let lo = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        if hi <= lo || hi > c.rows.get(&c.tcx.row_of(end).0)?.0 {
            return None;
        }
        let place = Self::product_place(c, slot)?;
        let paths = self.field_paths(place)?;
        if self.sample(c, place, &paths, test)? != Access::Read {
            return None;
        }

        // Follow borrowck's predecessors, including false edges. On a
        // later pattern the compiler can deny a read via such an edge
        // even if a run-time test would exclude the earlier pattern.
        // Stop at this switch. Reassignment, a second move or another
        // entry invalidates this explanation of the merged state.
        let mut visited = BTreeSet::new();
        let mut todo = vec![entry];
        let mut taken = None;
        while let Some(at) = todo.pop() {
            if !visited.insert(at) {
                continue;
            }
            for &q in c.prev.get(&at)? {
                if q == test {
                    continue;
                }
                if q==entry || !test.dominates(q,c.mir.basic_blocks.dominators()) ||
                   self.md.init_loc_map[q].iter().any(|&i|self.md.move_paths[self.md.inits[i].path].place.local==slot.local) ||
                   c.mir[q.block].statements.get(q.statement_index).is_some_and(|s|
                       matches!(s.kind,StatementKind::StorageLive(l)|StatementKind::StorageDead(l) if l==slot.local)) {
                    return None;
                }
                for &m in &self.md.loc_map[q] {
                    let path = self.md.moves[m].path;
                    let raw = self.md.move_paths[path].place;
                    if raw.local != slot.local {
                        continue;
                    }
                    let span = c.mir.source_info(q).span;
                    if !paths.contains(&path)
                        || span.is_dummy()
                        || span.from_expansion()
                        || !guards
                            .iter()
                            .any(|g| !g.from_expansion() && g.contains(span))
                        || c.rows.get(&c.tcx.end_row_of(span).0)?.0 > lo
                        || !matches!(c.assignment(q),Some((_,Rvalue::Use(Operand::Move(p)))) if *p==raw)
                        || taken.is_some_and(|old| old != (q, path))
                    {
                        return None;
                    }
                    taken = Some((q, path));
                }
                todo.push(q);
            }
        }
        let (moved, path) = taken?;
        let witness = MarkWitness::Point(Cut::Before(entry));
        let (fact, explanation) = self.access(c, slot, &witness)?;
        let Fact::Access {
            place: owner,
            access,
            readable_fields,
            ..
        } = &fact
        else {
            return None;
        };
        if owner.id != *slot || !readable_fields.is_empty() {
            return None;
        }
        let raw = self.md.move_paths[path].place;
        let partial = match access {
            Access::Moved { possible: true } if raw == place => false,
            Access::PartMoved {
                missing: Some(missing),
                readable: None,
            } if matches!(
                raw.projection.as_slice(),
                [ProjectionElem::Downcast(..), ProjectionElem::Field(..)]
            ) && PlaceId::new(c.tcx, raw) == missing.id =>
            {
                true
            }
            _ => return None,
        };
        let evidence=format!("branch {:?} arm {index}, intact on {test:?} to {entry:?}, earlier test move {path:?} at {moved:?} reaches that entry. {explanation}",branch.hir_id);
        Some((fact, witness, evidence, partial))
    }
}
