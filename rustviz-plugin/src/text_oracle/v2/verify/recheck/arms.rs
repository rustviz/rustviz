//! Check the final move and its proposed heading, starting at entry.
//! A pattern which shares a destination with a guard failure needs
//! every way in. Merely seeing a switch's otherwise edge is insufficient.
use super::*;
use rustc_hir as hir;
use rustc_span::Span;

struct WildcardAt {
    at: Span,
    matches: Vec<Span>,
}

impl<'a> Visitor<'a> for WildcardAt {
    fn visit_arm(&mut self, arm: &'a hir::Arm<'a>) {
        if arm.guard.is_none()
            && matches!(arm.pat.kind, hir::PatKind::Wild)
            && !arm.span.from_expansion()
            && arm.body.span.contains(self.at)
        {
            self.matches.push(arm.span);
        }
        hir::intravisit::walk_arm(self, arm)
    }
}

impl Compiler<'_, '_> {
    pub(super) fn wildcard_move(&self, p: &Proven, target: &str, edges: &[Edge]) -> Option<()> {
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return None;
        };
        let span = self.mir.source_info(at).span;
        if span.is_dummy()
            || span.is_empty()
            || span.from_expansion()
            || edges.is_empty()
            || format!("{at:?}") != target
        {
            return None;
        }
        let mut arm = WildcardAt {
            at: span,
            matches: Vec::new(),
        };
        let id = self.mir.source.def_id().as_local()?;
        arm.visit_expr(self.tcx.hir_body_owned_by(id).value);
        only(arm.matches.into_iter())?;
        // Block the proposed switches. There must be no bypass, and
        // each listed transition must itself force the move.
        let mut work = vec![START_BLOCK];
        let mut seen = BTreeSet::new();
        let mut found = BTreeSet::new();
        while let Some(bb) = work.pop() {
            if bb == at.block {
                return None;
            }
            if !seen.insert(bb) {
                continue;
            }
            let end = self.mir.terminator_loc(bb);
            for next in self.mir[bb].terminator().successors() {
                let pair = (end, next.start_location());
                if self.mir[next].is_cleanup || !self.real_edge(end, pair.1) {
                    continue;
                }
                if edges.contains(&pair) {
                    if !must_visit(self.mir, next, at.block) {
                        return None;
                    }
                    found.insert(pair);
                } else {
                    work.push(next);
                }
            }
        }
        (found.len() == edges.len()).then_some(())
    }

    // Start with the actual delivery operand. Between the read of
    // the binding and this use the temporary must survive intact,
    // with no normal or exceptional escape and no other assignment.
    pub(super) fn check_joined_payload(&self, p: &Proven) -> Option<()> {
        let Fact::Handoff { delivery: d } = p.fact() else {
            return None;
        };
        let MarkWitness::Point(Cut::At(read)) = p.domain.witness else {
            return None;
        };
        let &[origin, store] = p.route.as_slice() else {
            return None;
        };
        if origin != read || read != d.read || read.block == store.block {
            return None;
        }
        let (dest, Rvalue::Aggregate(_, args)) = self.assignment(store)? else {
            return None;
        };
        let Recipient::Binding { root, .. } = &d.destination else {
            return None;
        };
        let Operand::Move(temp) = only(args.iter())? else {
            return None;
        };
        let (slot, Rvalue::Use(Operand::Move(source))) = self.assignment(read)? else {
            return None;
        };
        let ItemOrigin::Binding {
            place,
            mode: Pass::Move,
        } = &d.origin
        else {
            return None;
        };
        if temp != slot
            || place.id != PlaceId::new(self.tcx, *source)
            || *root != PlaceId::new(self.tcx, *dest)
        {
            return None;
        }
        let mut at = read.successor_within_block();
        let mut crossed = false;
        while at != store {
            if let Some(s) = self.mir[at.block].statements.get(at.statement_index) {
                match s.kind {
                    StatementKind::Nop => (),
                    StatementKind::StorageDead(q) | StatementKind::StorageLive(q)
                        if q != temp.as_local()? =>
                    {
                        ()
                    }
                    _ => return None,
                }
                at = at.successor_within_block();
            } else {
                let TerminatorKind::Goto { target } = self.term(at)? else {
                    return None;
                };
                if crossed || *target != store.block {
                    return None;
                }
                at = target.start_location();
                crossed = true;
            }
        }
        crossed.then_some(())
    }
}
