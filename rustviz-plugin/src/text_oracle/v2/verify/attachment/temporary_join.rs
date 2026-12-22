//! A failed while-let test and an explicit break can meet at one
//! mark. Check whether the break consumed the entire payload of
//! the same temporary. The failed test still has its own Drop.
use super::*;

impl Compiler<'_, '_> {
    // Require the very same normal successor after retiring the
    // temporary, with no intervening call, test or other destructor.
    fn after_temporary(&self, local: Local, at: Location) -> Option<BasicBlock> {
        let TerminatorKind::Drop { place, target, replace:false, .. } = self.term(at)? else {return None};
        let start = target.start_location();
        if place.as_local() != Some(local) || !self.real_edge(at,start)
            || self.mir[*target].is_cleanup {return None}
        let (dead, rest) = self.mir[*target].statements.split_first()?;
        if !matches!(dead.kind, StatementKind::StorageDead(l) if l == local)
            || !rest.iter().all(|s| match &s.kind {
                StatementKind::StorageLive(l) | StatementKind::StorageDead(l) => *l != local,
                StatementKind::Assign(a) => a.0.as_local().is_some_and(|l| l != local)
                    && matches!(&a.1, Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_unit()),
                StatementKind::Nop => true,
                _ => false,
            }) {return None}
        let TerminatorKind::Goto { target: join } = self.term(self.mir.terminator_loc(*target))?
            else {return None};
        Some(*join)
    }

    pub(in super::super) fn empty_break(
        &self, p: &Proven, split: Location, leg: Location,
    ) -> Option<(Location, Location, Location, BasicBlock)> {
        let Fact::Drop { temporary:true, decision:DropDecision::Direct, flag:false,
            place, exit:None, .. } = p.fact() else {return None};
        let local = place.id.local;
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {return None};
        if !place.id.projection.is_empty() || at != leg || !self.independent_slot(local)
            || self.mir.local_decls[local].is_user_variable() {return None}
        let join = self.after_temporary(local, at)?;
        let ty::Adt(adt, _) = *self.mir.local_decls[local].ty.kind() else {return None};
        if !adt.is_enum() || adt.has_dtor(self.tcx) {return None}
        let TerminatorKind::SwitchInt { discr,targets } = self.term(split)? else {return None};
        let &[read] = self.definitions.get(&discr.place()?.as_local()?)?.as_slice() else {return None};
        let (_,Rvalue::Discriminant(src)) = self.assignment(read)? else {return None};
        if src.as_local() != Some(local) || self.straight(read,split) != Some(1) {return None}
        let (selected, other) = only(adt.discriminants(self.tcx).filter_map(|(idx,d)| {
            let q = targets.target_for_value(d.val).start_location();
            (q != leg && self.real_edge(split,q)).then_some((idx,q))
        }))?;
        if adt.variant(selected).fields.len() != 1 {return None}
        let uses = self.uses.touches.get(&local)?;
        let taken = only(uses.iter().copied().filter(|&q| {
            matches!(self.assignment(q), Some((dest,Rvalue::Use(Operand::Move(part))))
                if dest.local != local && part.local == local && matches!(part.projection[..],
                    [ProjectionElem::Downcast(_,v),ProjectionElem::Field(f,_)] if v == selected && f.index()==0))
                && self.run(other,q).is_some()
        }))?;
        let skipped = only(self.uses.drops.get(&local)?.iter().copied().filter(|&q| {
            q != at && self.after_temporary(local,q) == Some(join)
        }))?;
        let (span,"break",jump) = self.unique_jump(local,skipped)? else {return None};
        let id = only(self.extents.jumps.iter().filter_map(|&id| {
            let hir::Node::Expr(e) = self.tcx.hir_node(id) else {return None};
            let hir::ExprKind::Break(dest,_) = e.kind else {return None};
            span.source_equal(e.span).then_some(dest.target_id.ok()?)
        }))?;
        let hir::Node::Expr(e) = self.tcx.hir_node(id) else {return None};
        let dom = self.mir.basic_blocks.dominators();
        if !matches!(e.kind,hir::ExprKind::Loop(_,_,hir::LoopSource::While,_))
            || !e.span.contains(self.mir.source_info(split).span)
            || !taken.dominates(jump,dom) || !jump.dominates(skipped,dom) {return None}
        // Go back as far as the move on every real route to the
        // retiring Drop. An intervening use or a refill defeats it.
        let mut work = vec![skipped];
        let mut seen = BTreeSet::new();
        while let Some(q) = work.pop() {
            if !seen.insert(q) || q == taken {continue}
            if q != skipped && uses.contains(&q) {return None}
            work.extend(self.prev.get(&q)?.iter().copied().filter(|&a|self.real_edge(a,q)));
        }
        seen.contains(&taken).then_some((taken,jump,skipped,join))
    }
}
