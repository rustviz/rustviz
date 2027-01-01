//! The intrinsic is already a single projected store and a box move
//! in analysis MIR. Only those projections can enter this module.
use super::*;
use mir::{visit::Visitor, PlaceElem as P, Rvalue as R};

impl<'tcx> Reader<'_, 'tcx> {
    pub(super) fn boxed(
        &self,
        [alloc, store, forward]: [Location; 3],
        argument: &Operand<'tcx>,
        (item, n): (Ty<'tcx>, u64),
        program: &mut Program,
        inputs: &mut BTreeSet<Local>,
    ) -> Check<ty::UserTypeAnnotationIndex> {
        let tcx = self.tcx;
        let b = self.body;
        let bad = (UnsupportedValue, self.inv.span);
        let a = self.function(alloc)?;
        if tcx.def_kind(a.id) != rustc_hir::def::DefKind::AssocFn
            || tcx.item_name(a.id).as_str() != "new_uninit"
            || !a.args.is_empty()
            || !a.result.is_box()
            || a.params.len() != 1
        {
            return Err(bad);
        }
        let array = a.params.type_at(0);
        let ty::Array(t, length) = *array.kind() else {
            return Err(bad);
        };
        if !self.same(t, item) || n == 0 || length.try_to_target_usize(tcx) != Some(n) {
            return Err(bad);
        }
        let assignment = |loc: Location| match b[loc.block]
            .statements
            .get(loc.statement_index)
            .map(|s| &s.kind)
        {
            Some(S::Assign(pair)) => Ok(&**pair),
            _ => Err(bad),
        };
        let (target, R::Aggregate(kind, args)) = assignment(store)? else {
            return Err(bad);
        };
        let mir::AggregateKind::Array(ty) = **kind else {
            return Err(bad);
        };
        if !self.same(ty, item) || args.len() as u64 != n || target.local != a.to {
            return Err(bad);
        }
        let [P::Deref, fields @ ..] = target.projection.as_ref() else {
            return Err(bad);
        };
        // Check every field type against the actual instantiated
        // representation, including the union selection.
        let mut current = a.result.boxed_ty().ok_or(bad)?;
        if fields.len() != 3 {
            return Err(bad);
        }
        for (project, index) in fields.iter().zip([1, 0, 0]) {
            let P::Field(i, t) = *project else {
                return Err(bad);
            };
            let ty::Adt(d, params) = *current.kind() else {
                return Err(bad);
            };
            if d.is_enum()
                || i.index() != index
                || !d
                    .non_enum_variant()
                    .fields
                    .get(i)
                    .is_some_and(|f| self.same(f.ty(tcx, params), t))
            {
                return Err(bad);
            }
            current = t;
        }
        if !self.same(current, array) {
            return Err(bad);
        }
        for operand in args.iter() {
            self.input(operand, inputs)?;
            if !self.same(operand.ty(&b.local_decls, tcx), item) {
                return Err((Type, self.inv.span));
            }
        }
        let (dst, R::Use(Operand::Move(from))) = assignment(forward)? else {
            return Err(bad);
        };
        let Operand::Move(out) = argument else {
            return Err(bad);
        };
        if from.as_local() != Some(a.to)
            || dst != out
            || !dst.projection.is_empty()
            || !self.same(b.local_decls[dst.local].ty, a.result)
        {
            return Err(bad);
        }
        for l in [a.to, dst.local] {
            self.scratch(l, program)?;
            program.boxes.insert(l);
        }
        program.private.extend([alloc, forward]);
        a.annotation.ok_or(bad)
    }
}

#[derive(Default)]
struct Touches(Vec<Local>);
impl<'tcx> Visitor<'tcx> for Touches {
    fn visit_local(&mut self, l: Local, _: mir::visit::PlaceContext, _: Location) {
        self.0.push(l);
    }
}

impl Program {
    pub(super) fn storage(
        &mut self,
        b: &Body<'_>,
        path: &[Location],
        mut inputs: BTreeMap<Local, rustc_span::ExpnId>,
        ways: &[u64],
    ) -> Check<()> {
        if self.calls.is_empty() {
            return Ok(());
        }
        // A coerced argument can be the final reborrow of a private
        // pointer. When the list is discarded its base can die at
        // the macro's delimiter as well. Follow only the actual
        // chain backing an input. Each Ref is still a public check.
        for &loc in path.iter().rev() {
            let Some(s) = b[loc.block].statements.get(loc.statement_index) else {
                continue;
            };
            let S::Assign(pair) = &s.kind else { continue };
            let Some(&id) = pair.0.as_local().and_then(|l| inputs.get(&l)) else {
                continue;
            };
            let R::Ref(_, _, source) = pair.1 else {
                continue;
            };
            let l = source.local;
            if matches!(source.projection.as_ref(), [P::Deref])
                && l.index() > b.arg_count
                && !b.local_decls[l].is_user_variable()
                && inputs.insert(l, id).is_some()
            {
                return Err((UnsupportedOperand, s.source_info.span));
            }
        }
        let mut live = BTreeMap::<Local, u64>::new();
        let mut visits = Touches::default();
        let generated = |l: Local, at: Span| {
            let id = at.ctxt().outer_expn();
            inputs.get(&l) == Some(&id)
                || (self.scratch.contains(&l)
                    && b.local_decls[l].source_info.span.ctxt().outer_expn() == id)
        };
        let mut drops = BTreeSet::new();
        for &loc in path {
            let at = b.source_info(loc).span;
            let bb = &b[loc.block];
            let bad = (UnsupportedStatement, at);
            let mask = ways[loc.block.index()];
            let present = |l| live.get(&l).is_some_and(|v| mask != 0 && mask & !*v == 0);
            visits.0.clear();
            if let Some(stmt) = bb.statements.get(loc.statement_index) {
                match stmt.kind {
                    S::StorageLive(l) if self.scratch.contains(&l) => {
                        if b.local_decls[l].source_info.span != at
                            || mask == 0
                            || live.insert(l, mask).is_some()
                        {
                            return Err(bad);
                        }
                        self.support.insert(loc);
                        continue;
                    }
                    S::StorageDead(l) => {
                        if self.scratch.contains(&l) {
                            if !present(l) {
                                return Err(bad);
                            }
                            *live.get_mut(&l).unwrap() &= !mask;
                        }
                        // In an arm even the conversion of a written
                        // argument can have its storage ended by vec!.
                        // Cover only the end, never its definition or use.
                        let decl = &b.local_decls[l];
                        let inner_address = at.from_expansion()
                            && l.index() > b.arg_count
                            && !decl.is_user_variable()
                            && decl.ty.is_ref()
                            && self.calls.values().any(|c| {
                                c.invocation.id == at.ctxt().outer_expn()
                                    && c.invocation
                                        .span
                                        .contains(decl.source_info.span.source_callsite())
                            });
                        if generated(l, at) || inner_address {
                            self.support.insert(loc);
                        }
                        continue;
                    }
                    _ => visits.visit_statement(stmt, loc),
                }
            } else {
                let term = bb.terminator();
                if let T::Drop {
                    place,
                    replace: false,
                    ..
                } = term.kind
                {
                    if generated(place.local, at) {
                        if !place.projection.is_empty()
                            || !drops.insert(place.local)
                            || (self.scratch.contains(&place.local) && !present(place.local))
                        {
                            return Err(bad);
                        }
                        self.support.insert(loc);
                        continue;
                    }
                }
                visits.visit_terminator(term, loc);
            }
            for &l in &visits.0 {
                if self.scratch.contains(&l) && !present(l) {
                    return Err(bad);
                }
                if self.boxes.contains(&l)
                    && !(self.private.contains(&loc)
                        || self.arrays.contains_key(&loc)
                        || self.calls.contains_key(&loc))
                {
                    return Err(bad);
                }
            }
        }
        if live.len() != self.scratch.len() || live.values().any(|&mask| mask != 0) {
            return Err((UnsupportedStatement, b.span));
        }
        for (block, bb) in b
            .basic_blocks
            .iter_enumerated()
            .filter(|(_, bb)| bb.is_cleanup)
        {
            for (statement_index, stmt) in bb.statements.iter().enumerate() {
                visits.0.clear();
                visits.visit_statement(
                    stmt,
                    Location {
                        block,
                        statement_index,
                    },
                );
                if visits.0.iter().any(|l| self.boxes.contains(l)) {
                    return Err((Cleanup, stmt.source_info.span));
                }
            }
            let t = bb.terminator();
            if let T::Drop {
                place,
                replace: false,
                ..
            } = t.kind
            {
                if generated(place.local, t.source_info.span) && place.projection.is_empty() {
                    self.support.insert(b.terminator_loc(block));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn the_array_and_both_boxes_belong_to_one_invocation() {
    crate::steps::compiler_test::with_compiler("20/list_inputs", |tcx, file| {
        let id = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "pair")
            .unwrap();
        let chain = lowered::read(tcx, &file, id).unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, id);
        let b = &facts.body;
        let accepts = |body| {
            let mut bangs = file
                .snippet(file.written(b.span).unwrap())
                .match_indices('!')
                .map(|(i, _)| b.span.lo() + BytePos(i as u32))
                .collect();
            Program::read(
                tcx,
                &file,
                &body,
                chain.normal.single().unwrap(),
                &chain.normal,
                &mut bangs,
            )
            .is_ok()
                && bangs.is_empty()
        };
        assert!(accepts(b.clone()));
        let pairs: Vec<_> = chain.vectors.arrays.iter().map(|(&a, &c)| (a, c)).collect();
        let [(array, call), (other, second)] = pairs[..] else {
            panic!()
        };
        let block = |loc: Location| &b[loc.block];
        let S::Assign(wrong) = &block(other).statements[other.statement_index].kind else {
            panic!()
        };
        let T::Call {
            args: other_args, ..
        } = &block(second).terminator().kind
        else {
            panic!()
        };
        for change in ["box", "operand", "caller", "store", "move"] {
            let mut altered = b.clone();
            let blocks = altered.basic_blocks.as_mut_preserves_cfg();
            if change == "caller" {
                let T::Call { args, .. } = &mut blocks[call.block].terminator_mut().kind else {
                    panic!()
                };
                args[0].node = other_args[0].node.clone();
            } else {
                let s = &mut blocks[array.block].statements[array.statement_index];
                let S::Assign(pair) = &mut s.kind else {
                    panic!()
                };
                let R::Aggregate(_, inputs) = &mut pair.1 else {
                    panic!()
                };
                match change {
                    "box" => pair.0.local = wrong.0.local,
                    "operand" => {
                        let R::Aggregate(_, other) = &wrong.1 else {
                            panic!()
                        };
                        inputs.raw[0] = other.raw[0].clone();
                    }
                    "store" => s.source_info.span = b.source_info(other).span,
                    "move" => inputs.raw[0] = inputs.raw[0].to_copy(),
                    _ => unreachable!(),
                }
            }
            assert!(!accepts(altered), "accepted {change}");
        }
    });
}
