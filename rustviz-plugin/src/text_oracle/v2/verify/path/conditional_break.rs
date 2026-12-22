//! A break value can be conditional even if there is no single
//! controlling edge. A short-circuit OR has two successful edges.
//! The nested choice feeds one common aggregate on either success.
use super::*;
use roxmltree::Node;
use rustc_hir::{self as hir, def::Res, QPath};

struct Staged {
    branch: u32,
    left: String,
    right: String,
    tests: [Location; 2],
    moves: [(Location, PlaceId); 2],
    store: Location,
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(in super::super) fn split_bool(&self, expr: &Expr<'_>) -> Option<(Location, BasicBlock, BasicBlock, String)> {
        let ExprKind::Path(QPath::Resolved(None, path)) = expr.kind else {
            return None;
        };
        let Res::Local(id) = path.res else {
            return None;
        };
        if expr.span.from_expansion() {
            return None;
        }
        let mut tests = self.reachable.iter().filter_map(|&split| {
            let TerminatorKind::SwitchInt { discr, targets } = self.term(split)? else {
                return None;
            };
            let cond = discr.place()?.as_local()?;
            let &[copy] = self.definitions.get(&cond)?.as_slice() else {
                return None;
            };
            let (tmp, Rvalue::Use(Operand::Copy(src))) = self.assignment(copy)? else {
                return None;
            };
            let local = src.as_local()?;
            let decl = self.declaration(local)?;
            if tmp.as_local() != Some(cond)
                || decl.id != id
                || decl.mutable
                || !self.mir.local_decls[local].ty.is_bool()
                || self.exposed.contains(&local)
                || !self.mir.args_iter().any(|l| l == local)
                || self.shadowed.contains(&local)
                || copy.block != split.block
                || copy.successor_within_block() != split
                || self.mir.source_info(copy).span != expr.span
            {
                return None;
            }
            let yes = targets.target_for_value(1);
            let no = targets.target_for_value(0);
            let name = self.named(*src)?.name;
            if yes == no || self.tcx.sess.source_map().span_to_snippet(expr.span).ok()? != name {
                return None;
            }
            Some((split, yes, no, name))
        });
        let result = tests.next()?;
        tests.next().is_none().then_some(result)
    }

    fn staged_break(&self, p: &Proven) -> Option<Staged> {
        let Fact::Store {
            dest,
            origin: Some(StoreOrigin::Aggregate { .. }),
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(store)) = p.domain.witness else {
            return None;
        };
        let (place, Rvalue::Aggregate(_, args)) = self.assignment(store)? else {
            return None;
        };
        let [Operand::Move(tmp)] = args.raw.as_slice() else {
            return None;
        };
        let &[one, two] = self.definitions.get(&tmp.as_local()?)?.as_slice() else {
            return None;
        };
        if self.named(*place)? != *dest
            || p.cue.is_some()
            || p.execution.branch_description.is_some()
        {
            return None;
        }
        let span = self.mir.source_info(store).span;
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().expect_local())
            .owner;
        let mut matches = self
            .tcx
            .hir_owner_nodes(owner)
            .nodes
            .iter()
            .filter_map(|node| {
                let hir::Node::Expr(e) = node.node else {
                    return None;
                };
                let ExprKind::If(test, yes, None) = e.kind else {
                    return None;
                };
                let test = if let ExprKind::DropTemps(q) = test.kind {
                    q
                } else {
                    test
                };
                let ExprKind::Binary(op, l, r) = test.kind else {
                    return None;
                };
                if op.node != hir::BinOpKind::Or
                    || !yes.span.contains(span)
                    || e.span.from_expansion()
                {
                    return None;
                }
                let ExprKind::Block(block, _) = yes.kind else {
                    return None;
                };
                let [stmt] = block.stmts else { return None };
                let hir::StmtKind::Semi(jump) = stmt.kind else {
                    return None;
                };
                let ExprKind::Break(dest, Some(value)) = jump.kind else {
                    return None;
                };
                if value.span != span
                    || dest.label.is_none()
                    || !matches!(self.tcx.hir_node(dest.target_id.ok()?), hir::Node::Block(_))
                {
                    return None;
                }
                let (a, y, n, left) = self.split_bool(l)?;
                let (b, also, skip, right) = self.split_bool(r)?;
                let dom = self.mir.basic_blocks.dominators();
                let head = y.start_location();
                if b.block != n
                    || also != y
                    || skip == y
                    || !a.dominates(b, dom)
                    || !head.dominates(store, dom)
                    || !self.forces_test(y, store.block)
                    || !self.forces_test(START_BLOCK, a.block)
                    || self
                        .prev
                        .get(&head)?
                        .iter()
                        .any(|&src| src != a && src != b)
                {
                    return None;
                }
                let input = |at: Location| {
                    let (t, Rvalue::Use(Operand::Move(x))) = self.assignment(at)? else {
                        return None;
                    };
                    if t != tmp
                        || !span.contains(self.mir.source_info(at).span)
                        || !head.dominates(at, dom)
                        || at.dominates(store, dom)
                        || !self.forces_test(at.block, store.block)
                    {
                        return None;
                    }
                    Some((at, self.named(*x)?.id))
                };
                Some(Staged {
                    branch: e.hir_id.local_id.as_u32(),
                    left,
                    right,
                    tests: [a, b],
                    moves: [input(one)?, input(two)?],
                    store,
                })
            });
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    pub(in super::super) fn conditional_breaks(
        &self,
        proofs: &mut [Proven],
        nodes: &[Node<'_, '_>],
    ) {
        for i in 0..proofs.len() {
            if !matches!(proofs[i].fact(), Fact::Store { .. })
                || !nodes
                    .get(proofs[i].node())
                    .is_some_and(|n| n.attribute("data-rv-event") == Some("staged_init"))
            {
                continue;
            }
            let Some(s) = self.staged_break(&proofs[i]) else {
                continue;
            };
            for p in proofs.iter_mut() {
                if p.execution.branch_description.is_some() {
                    continue;
                }
                let selected=s.moves.iter().any(|(at,id)|{
                    matches!(p.domain.witness,MarkWitness::Point(Cut::At(q)) if q==*at)
                    && match &p.fact{
                        Fact::Handoff{delivery:d}=>d.source_side && d.input.as_ref()==Some(id) && d.read==*at &&
                                matches!(&d.parcel,Some(Parcel::Pending{store}) if *store==format!("{:?}",s.store))
                                && p.route().last()==Some(&s.store),
                        Fact::Consumed{source,..}=>&source.id==id,
                        _=>false,
                    }
                });
                if selected && p.cue.is_none() {
                    p.execution.branch_description = Some(Box::new(BranchDescription::Path));
                    p.evidence.push_str(&format!(
                        "; alternative supplying the break value at {:?}",
                        s.store
                    ));
                }
            }
            proofs[i].execution.branch_description = Some(Box::new(BranchDescription::BreakTest {
                expression: s.branch,
                written: format!("{} || {}", s.left, s.right),
                sites: vec![s.tests[0], s.tests[1], s.store],
            }));
        }
    }
}
