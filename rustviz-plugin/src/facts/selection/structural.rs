//! Path-local observations from the compiler CFG. These facts need
//! no prediction about a runtime input or a switch outcome.
use super::*;

pub(super) fn cyclic(b: &Body<'_>, bb: BasicBlock) -> bool {
    let mut seen = BTreeSet::new();
    let mut queue = vec![bb];
    while let Some(cur) = queue.pop() {
        if !seen.insert(cur) {
            continue;
        }
        if seen.len() > 256 {
            return true;
        }
        for s in b[cur].terminator().successors() {
            if s == bb {
                return true;
            }
            queue.push(s);
        }
    }
    false
}

// These observations also apply off the known execution prefix. They are
// conditional on reaching the compiler site, including on loop back edges.
impl<'a, 'tcx> Walk<'a, 'tcx> {
    fn only_payload(&self, rv: &Rvalue<'tcx>) -> Option<Local> {
        let Rvalue::Use(Operand::Move(p)) = rv else { return None };
        let [ProjectionElem::Downcast(_, idx), ProjectionElem::Field(f, _)] = p.projection.as_ref() else {
            return None;
        };
        let adt = self.body.local_decls[p.local].ty.ty_adt_def()?;
        (adt.is_enum() && adt.variant(*idx).fields.len() == 1 && f.index() == 0).then_some(p.local)
    }

    pub(super) fn describe(&mut self) {
        use visit::{PlaceContext, Visitor};
        struct Uses(BTreeMap<Local, Vec<Location>>);
        impl<'tcx> Visitor<'tcx> for Uses {
            fn visit_local(&mut self, l: Local, c: PlaceContext, at: Location) {
                if c.is_use() {
                    self.0.entry(l).or_default().push(at);
                }
            }
        }
        let mut uses = Uses(BTreeMap::new());
        uses.visit_body(self.body);
        let b = self.body;
        for (bb, data) in b.basic_blocks.iter_enumerated() {
            if data.is_cleanup {
                continue;
            }
            let mut via = BTreeMap::new();
            let mut reads = BTreeMap::new();
            for (i, st) in data.statements.iter().enumerate() {
                let at = Location { block: bb, statement_index: i };
                let StatementKind::Assign(a) = &st.kind else { continue };
                let (dst, rv) = &**a;
                let Some(to) = dst.as_local() else {
                    via.clear();
                    continue;
                };
                if let Some(from) = self.only_payload(rv).filter(|_| self.named.contains(&to)) {
                    self.result.removed.insert(from, (at, to));
                }
                let origin = match rv {
                    Rvalue::Ref(_, kind, p) if matches!(p.projection.as_ref(), [ProjectionElem::Deref]) => {
                        Some((p.local, matches!(kind, BorrowKind::Mut { .. }), false))
                    }
                    Rvalue::Use(Operand::Move(p))
                        if p.projection.is_empty() && b.local_decls[p.local].ty.is_mutable_ptr() =>
                    {
                        Some((p.local, true, true))
                    }
                    _ => None,
                };
                if let Some((src, mutable, moved)) = origin {
                    let (root, has_move) = via.get(&src).copied().unwrap_or((src, false));
                    if src == root {
                        reads.insert(root, at);
                    }
                    if self.named.contains(&to) && self.named.contains(&root) && mutable && root != to {
                        if has_move {
                            self.result.handoff.push((at, root, to));
                        } else if !moved || src != root {
                            self.result.reborrows.entry(to).or_default().push((at, root));
                        }
                    }
                    via.insert(to, if self.named.contains(&to) { (to, false) } else { (root, has_move || moved) });
                } else {
                    via.remove(&to);
                }
            }
            let at = b.terminator_loc(bb);
            if let Some(g) = self.length_gate(bb) {
                self.result.length_tests.push(g);
            }
            match &data.terminator().kind {
                TerminatorKind::Call { func, args, destination, .. }
                    if args.len() == 1 && destination.ty(b, self.tcx).ty.is_unit() =>
                {
                    let Some((id, _)) = func.const_fn_def() else { continue };
                    let Some(name) = self.tcx.opt_item_name(id) else { continue };
                    let Some(arg) = args[0].node.place().and_then(|p| p.as_local()) else { continue };
                    let Some(&(root, moved)) = via.get(&arg) else { continue };
                    if !self.named.contains(&root) || !b.local_decls[root].ty.is_ref() {
                        continue;
                    }
                    let after = uses.0.get(&root).into_iter().flatten().any(|u| {
                        if u.block == bb {
                            u.statement_index >= at.statement_index
                        } else {
                            !b.basic_blocks.dominators().dominates(u.block, bb)
                        }
                    });
                    if !after && !cyclic(b, bb) && !self.exposed.contains(&root) {
                        self.result.last_call.insert(root, (reads.get(&root).copied().unwrap_or(at), name.to_string()));
                    }
                    // Moving an &mut into a generic call consumes it. Require
                    // an actual &mut *root operand, never just that type.
                    if !moved
                        && arg != root
                        && reads.contains_key(&root)
                        && self.result.order.contains_key(&at)
                        && b.local_decls[arg].ty.is_mutable_ptr()
                        && b.local_decls[root].ty.is_mutable_ptr()
                    {
                        self.result.through_call.insert(root, (at, name.to_string()));
                    }
                }
                TerminatorKind::Drop { place, target, .. }
                    if place.projection.is_empty() && self.complementary(bb, place.local, *target).is_some() =>
                {
                    self.result.replaced.insert((at, place.local));
                }
                _ => {}
            }
        }
        for (&l, defs) in &self.result.reborrows {
            if let [.., (a, x), (c, y)] = defs.as_slice() {
                let preds = b.basic_blocks.predecessors();
                if x == y
                    && preds[a.block].len() == 1
                    && preds[a.block] == preds[c.block]
                    && a.block != c.block
                    && matches!(&b[preds[a.block][0]].terminator().kind,TerminatorKind::SwitchInt{targets,..} if targets.all_targets().len()==2)
                {
                    self.result.pair.insert(l);
                }
            }
        }
        if let Some(def) =
            b.source.def_id().as_local().filter(|_| self.result.writes.iter().any(|w| w.previous.is_some()))
        {
            for (span, _, path) in crate::facts::draw_model::cond_falls(self.tcx, def) {
                if !matches!(path, crate::facts::draw_model::CondPath::Guard(_)) {
                    continue;
                }
                for w in &self.result.writes {
                    if span.contains(b.source_info(w.at).span) {
                        self.result.guards.insert(w.at);
                    }
                }
            }
        }
    }

    // A whole, two-String argument is replaced from two arms. In each,
    // exactly one field moves into the RHS. The other still needs drop.
    fn complementary(&self, bb: BasicBlock, old: Local, next: BasicBlock) -> Option<()> {
        let b = self.body;
        if !b.args_iter().any(|l| l == old) {
            return None;
        }
        let ty::Adt(d, args) = *b.local_decls[old].ty.kind() else { return None };
        if !d.is_struct() || d.has_dtor(self.tcx) {
            return None;
        }
        let fields = &d.non_enum_variant().fields;
        if fields.len() != 2 || !fields.iter().all(|f| string(self.tcx, f.ty(self.tcx, args))) {
            return None;
        }
        let StatementKind::Assign(a) = &b[next].statements.first()?.kind else { return None };
        let (to, Rvalue::Use(Operand::Move(src))) = &**a else { return None };
        if to.as_local() != Some(old) || src.as_local().is_none() {
            return None;
        }
        let preds = b.basic_blocks.predecessors();
        let [l, r] = preds[bb].as_slice() else { return None };
        let field = |mut block: BasicBlock| {
            for _ in 0..3 {
                match &b[block].terminator().kind {
                    TerminatorKind::Goto { .. } => {}
                    TerminatorKind::Drop { place, .. } if place.local != old && !place.is_indirect() => {}
                    _ => return None,
                }
                for st in b[block].statements.iter().rev() {
                    match &st.kind {
                        StatementKind::StorageLive(_) | StatementKind::StorageDead(_) => continue,
                        StatementKind::Assign(a) if a.0 == *src => {
                            let Rvalue::Aggregate(_, ops) = &a.1 else { return None };
                            let mut which = None;
                            for op in ops {
                                let Operand::Move(p) = op else { return None };
                                if p.local == old {
                                    let [ProjectionElem::Field(i, _)] = p.projection.as_ref() else { return None };
                                    if which.replace(i.index()).is_some() {
                                        return None;
                                    }
                                } else if p.as_local().is_none() {
                                    return None;
                                }
                            }
                            return which;
                        }
                        _ => return None,
                    }
                }
                let [prev] = preds[block].as_slice() else { return None };
                block = *prev;
            }
            None
        };
        if field(*l)? == field(*r)? {
            return None;
        }
        // Reject prior partial moves, escapes or mutation of the source.
        let mut count = 0;
        for data in b.basic_blocks.iter().filter(|d| !d.is_cleanup) {
            for st in &data.statements {
                if let StatementKind::Assign(a) = &st.kind {
                    match &a.1 {
                        Rvalue::Aggregate(_, ops) => {
                            count += ops.iter().filter(|op| matches!(op,Operand::Move(p) if p.local==old)).count()
                        }
                        Rvalue::Ref(_, _, p) | Rvalue::Use(Operand::Move(p)) if p.local == old => return None,
                        _ => {}
                    }
                }
            }
            if matches!(&data.terminator().kind,TerminatorKind::Call{args,..} if args.iter().any(|a|matches!(&a.node,Operand::Move(p) if p.local==old)))
            {
                return None;
            }
        }
        (count == 2).then_some(())
    }
}

// A String length comparison directly guards the subsequent test of
// the very Option whose payload supplied the String. Check the true
// successor, receiver adjustments and DefIds, not the printed condition.
impl<'a, 'tcx> Walk<'a, 'tcx> {
    fn length_gate(&self, bb: BasicBlock) -> Option<(Local, Location, Local, u128)> {
        let b = self.body;
        let tcx = self.tcx;
        let method = |bb: BasicBlock, expected: &str| {
            let TerminatorKind::Call { func, args, destination, target: Some(ret), .. } = &b[bb].terminator().kind
            else {
                return None;
            };
            let (id, _) = func.const_fn_def()?;
            let [arg] = args.as_ref() else { return None };
            if id.is_local()
                || !matches!(tcx.crate_name(id.krate).as_str(), "core" | "alloc")
                || !tcx.impl_of_assoc(id).is_some_and(|d| tcx.impl_opt_trait_ref(d).is_none())
                || tcx.opt_item_name(id)?.as_str() != expected
            {
                return None;
            }
            Some((arg.node.place()?.as_local()?, destination.as_local()?, *ret))
        };
        let (receiver, len, test) = method(bb, "len")?;
        let TerminatorKind::SwitchInt { discr, targets } = &b[test].terminator().kind else { return None };
        let next = targets.target_for_value(1);
        let (option_arg, _, _) = method(next, "is_some")?;
        let preds = b.basic_blocks.predecessors();
        if preds[test].as_slice() != [bb] || preds[next].as_slice() != [test] || next == targets.target_for_value(0) {
            return None;
        }
        let assigns = |block: BasicBlock| {
            b[block]
                .statements
                .iter()
                .enumerate()
                .filter_map(move |(i, st)| match &st.kind {
                    StatementKind::Assign(a) => Some((Location { block, statement_index: i }, a.0.as_local()?, &a.1)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let cmp = assigns(test);
        let [(_, result, Rvalue::BinaryOp(BinOp::Gt, ops))] = cmp.as_slice() else { return None };
        if ops.0.place()?.as_local() != Some(len) || discr.place()?.as_local() != Some(*result) {
            return None;
        }
        let n = self.read(&ops.1).number()?;
        let last = assigns(next);
        let [(at, r, Rvalue::Ref(_, BorrowKind::Shared, place))] = last.as_slice() else { return None };
        let opt = place.as_local()?;
        if option_arg != *r || !option(tcx, b.local_decls[opt].ty) {
            return None;
        }
        let chain = assigns(bb);
        let [.., (_, bound, Rvalue::Ref(_, BorrowKind::Shared, p)), (_, tmp, Rvalue::Ref(_, BorrowKind::Shared, q))] =
            chain.as_slice()
        else {
            return None;
        };
        if receiver != *tmp
            || q.local != *bound
            || !matches!(q.projection.as_ref(), [ProjectionElem::Deref])
            || !string(tcx, q.ty(b, tcx).ty)
        {
            return None;
        }
        if !matches!(p.projection.as_ref(),[ProjectionElem::Deref,ProjectionElem::Downcast(_,idx),ProjectionElem::Field(f,_)] if idx.index()==1 && f.index()==0)
        {
            return None;
        }
        let mut defs = b.basic_blocks.iter().flat_map(|bb| &bb.statements).filter_map(|st| match &st.kind {
            StatementKind::Assign(a) if a.0.local == p.local => Some(&a.1),
            _ => None,
        });
        if !matches!(defs.next(),Some(Rvalue::Ref(_,BorrowKind::Shared,x)) if x.as_local()==Some(opt))
            || defs.next().is_some()
        {
            return None;
        }
        Some((opt, *at, *bound, n))
    }
}
