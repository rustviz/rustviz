//! Replacing a value can leave the same origin in its binding's type.
//! Polonius can forget the first loan when the value moves out. Rustc
//! still extends the lifetime of that loan for a later use of the binding.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn reassigned_conflict(
        &self,
        local: Local,
        token: BorrowIndex,
        at: Location,
        after: Location,
    ) -> Option<(u32, Location, Location)> {
        let input = self.bwf.input_facts.as_ref()?;
        let table = self.bwf.location_table.as_ref()?;
        let point = table.start_index(at);
        if !input.loan_invalidated_at.contains(&(point, token)) {
            return None;
        }
        let (&issue, loan) = self.bwf.borrow_set.location_map().get_index(token.index())?;
        let k = token.index() as u32;
        let issued = self.raw.borrows.get(&k)?;
        let &[a,b] = self.definitions.get(&local)?.as_slice() else { return None };
        let steps = self.run_through(at);
        let (first, second) = if steps.get(&a)? < steps.get(&b)? { (a,b) } else { (b,a) };
        if issued.at != loc(issue)
            || issued.region != loan.region().as_u32()
            || !self.raw.holders(k).contains(&local.as_u32())
            || first.block != issue.block || second.block != first.block
            || steps.get(&issue)? >= steps.get(&first)?
            || steps.get(&second)? >= &0 || steps.get(&after)? <= &0
            || loan.borrowed_place().as_local().is_none()
            || !matches!(loan.kind(), BorrowKind::Shared)
        {
            return None;
        }
        // Look for the actual aggregate construction, using the exact
        // reference which rustc issued. An outlives comparison on its own
        // can be coincidental when two regions end at the same cut.
        let (dest, Rvalue::Aggregate(kind,fields)) = self.assignment(first)? else { return None };
        let arg = loan.assigned_place();
        let holder = arg.as_local()?;
        if dest.as_local()!=Some(local)
            || !matches!(**kind,AggregateKind::Adt(..))
            || fields.len()!=1
            || fields.iter().next()?.place()!=Some(arg)
            || self.definitions.get(&holder)?.as_slice()!=[issue]
            || self.assignment(second)?.0.as_local()!=Some(local)
        {
            return None;
        }
        let mut origins = input.use_of_var_derefs_origin.iter()
            .filter_map(|&(l,region)| (l==local).then_some(region));
        let origin = origins.next()?;
        if origins.any(|o|o!=origin)
            || input.universal_region.contains(&origin)
            || !self.bwf.region_inference_context.eval_outlives(
                loan.region(), ty::RegionVid::from_u32(origin.as_u32()))
        {
            return None;
        }
        let last = input.var_used_at.iter().filter_map(|&(l, p)| {
            let cut=table.to_location(p);
            let step=*steps.get(&cut)?;
            (l==local && step>steps[&second] && step<0).then_some((step,cut))
        }).max_by_key(|&(step,_)|step)?.1;
        if !self.continuous(token.index(), last)
            || !self.raw.regions.get(&origin.as_u32())?.contains(&loc(last))
            || steps.iter().any(|(&q,&pos)| {
                let killed = self.raw.killed.contains(&(k,loc(q)));
                let rewritten = self.raw.mir.steps.get(&loc(q))
                    .is_some_and(|step|step.defs.contains(&local.as_u32()));
                pos>steps[&issue] && pos<0 && killed
                    || pos>steps[&second] && pos<steps[&after] && rewritten
            })
        {
            return None;
        }
        // A use must really extend this same origin over the conflict.
        // Require the replacement to contribute a different loan to it.
        let old = crate::portable::full_polonius(self.mir.source.def_id(),input);
        if old.errors.get(&point).is_some_and(|v|v.contains(&token)) {
            return None;
        }
        let mut changed=input.clone();
        changed.var_used_at.push((local,table.start_index(after)));
        let extended=Output::compute(&changed,Algorithm::Naive,true);
        let held=extended.origin_contains_loan_at.get(&point)?.get(&origin)?;
        if held.len()!=1 {return None}
        let other=*held.iter().next()?;
        let (&saved, incoming)=self.bwf.borrow_set.location_map().get_index(other.index())?;
        (other!=token && incoming.borrowed_place()!=loan.borrowed_place()
            && steps.get(&saved)?>steps.get(&first)? && steps.get(&saved)?<steps.get(&second)?)
            .then_some((origin.as_u32(),second,last))
    }
}
