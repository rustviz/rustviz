//! Start at the diverging call. Walk backwards through the private
//! storage and drop suffix until every incoming edge is a test.
//! Only those switches have one ordinary continuation.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(in crate::steps) struct Gate {
    pub assertion: Site,
    pub success: BasicBlock,
    pub truth: bool,
    pub operand: Site,
}

#[derive(Default)]
pub(in crate::steps) struct Checks {
    pub gates: BTreeMap<BasicBlock, Gate>,
    pub outputs: BTreeMap<mir::Location, Site>,
    pub units: BTreeSet<Local>,
    pub support: BTreeSet<mir::Location>,
    pub(in crate::steps::lowered) by_context: std::collections::HashMap<SyntaxContext, Site>,
}

impl super::Checks {
    pub(super) fn panic<'tcx>(
        &mut self,
        tcx: TyCtxt<'tcx>,
        file: &File,
        b: &Body<'tcx>,
        failed: BasicBlock,
        panic: DefId,
        args: &[rustc_span::Spanned<Operand<'tcx>>],
        dest: Local,
    ) -> Check<()> {
        let at = b[failed].terminator().source_info.span;
        let bad = (Call, at);
        let ctx = at.ctxt();
        let span = crate::steps::expansion::assertion(tcx, at).ok_or(bad)?;
        let assertion = file.written(span)?;
        let private = |l: Local| l.index() > b.arg_count && !b.local_decls[l].is_user_variable();
        if tcx.def_path(panic).to_string_no_crate_verbose() != "::panicking::panic"
            || !matches!(args,[a] if matches!(&a.node, Operand::Constant(c)
                if c.user_ty.is_none() && matches!(c.const_,mir::Const::Val(mir::ConstValue::Slice{..},t)
                    if matches!(t.kind(),ty::Ref(_,inner,m) if !m.is_mut() && inner.is_str()))))
            || !private(dest)
            || !self.private.insert(dest)
            || self.boolean.by_context.insert(ctx, assertion).is_some()
            || !matches!(b[failed].statements.split_last(),Some((end,prev)) if matches!(end.kind,
                S::StorageLive(l) if l==dest && end.source_info.span.ctxt()==ctx)
                && prev.iter().all(|s|matches!(s.kind,S::StorageDead(l) if private(l))))
        {
            return Err(bad);
        }

        let mut work = vec![failed];
        let mut found = false;
        while let Some(bb) = work.pop() {
            if !self.failures.insert(bb) || b[bb].is_cleanup {
                return Err(bad);
            }
            for &source in &b.basic_blocks.predecessors()[bb] {
                let from = &b[source];
                let term = from.terminator();
                if from.is_cleanup {
                    return Err(bad);
                }
                match &term.kind {
                    T::SwitchInt { discr, targets } => {
                        let Some((0, no, yes)) = targets.as_static_if() else {
                            return Err(bad);
                        };
                        if no == yes || !discr.ty(&b.local_decls, tcx).is_bool() {
                            return Err(bad);
                        }
                        let truth = no == bb;
                        let success = if truth { yes } else { no };
                        let operand = file.written(term.source_info.span)?;
                        if operand.start <= assertion.start
                            || operand.end >= assertion.end
                            || self
                                .boolean
                                .gates
                                .insert(
                                    source,
                                    Gate {
                                        assertion,
                                        truth,
                                        success,
                                        operand,
                                    },
                                )
                                .is_some()
                        {
                            return Err(bad);
                        }
                        found = true;
                        continue;
                    }
                    T::Goto { target } if *target == bb => (),
                    T::Drop {
                        place,
                        target,
                        replace: false,
                        ..
                    } if *target == bb && place.as_local().is_some_and(private) => (),
                    _ => return Err(bad),
                }
                if !from
                    .statements
                    .iter()
                    .all(|s| matches!(s.kind,S::StorageDead(l) if private(l)))
                {
                    return Err(bad);
                }
                work.push(source);
            }
        }
        if !found {
            return Err(bad);
        }
        Ok(())
    }
}

impl Checks {
    pub(in crate::steps::lowered) fn complete(
        &mut self,
        b: &Body<'_>,
        normal: &[usize],
        bounds: &bounds::Bounds,
    ) -> Check<()> {
        if self.by_context.is_empty() {
            return Ok(());
        }
        let mut owed = self.by_context.clone();
        let private = |l: Local| l.index() > b.arg_count && !b.local_decls[l].is_user_variable();
        for &n in normal {
            let block = BasicBlock::from_usize(n);
            let bb = &b[block];
            for (statement_index, s) in bb.statements.iter().enumerate() {
                let loc = mir::Location {
                    block,
                    statement_index,
                };
                let at = s.source_info.span;
                let ctx = at.ctxt();
                let Some(&site) = self.by_context.get(&ctx) else {
                    continue;
                };
                match &s.kind {
                    S::StorageLive(l)
                        if private(*l)
                            && b.local_decls[*l].ty.is_unit()
                            && b.local_decls[*l].source_info.span.ctxt() == ctx =>
                    {
                        if !self.units.insert(*l) {
                            return Err((Expansion, at));
                        }
                    }
                    // The lifetime of a subscript can also end at
                    // this parenthesis. Its key already has a reader.
                    S::StorageDead(l) if private(*l) && bounds.support.contains(&loc) => continue,
                    S::StorageDead(l) if private(*l) => (),
                    S::Assign(a)
                        if matches!(&a.1,Rvalue::Use(Operand::Constant(c))
                        if c.const_.ty().is_unit() && matches!(c.const_,mir::Const::Val(..))
                        && c.user_ty.is_none()) =>
                    {
                        let l = a.0.as_local().ok_or((Projection, at))?;
                        if !b.local_decls[l].ty.is_unit()
                            || !at.is_empty()
                            || at.hi() != ctx.outer_expn_data().call_site.hi()
                            || owed.remove(&ctx) != Some(site)
                            || self.outputs.insert(loc, site).is_some()
                        {
                            return Err((UnsupportedValue, at));
                        }
                    }
                    _ => return Err((Expansion, at)),
                }
                self.support.insert(loc);
            }
            let term = bb.terminator();
            if self.by_context.contains_key(&term.source_info.span.ctxt()) {
                // Drops still belong to the temporary ledger. An unmatched
                // generated instruction is refused by the ordinary walk.
                if matches!(term.kind, T::Drop { .. }) {
                    continue;
                }
                if !matches!(term.kind, T::Goto { .. }) {
                    return Err((Expansion, term.source_info.span));
                }
                self.support.insert(b.terminator_loc(block));
            }
        }
        if !owed.is_empty() {
            return Err((Expansion, b.span));
        }
        Ok(())
    }
}
