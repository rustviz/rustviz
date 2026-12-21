//! A common receipt is fed by two moves on mutually exclusive edges.
//! Report both static sources. Repeated tests of an input do not
//! invalidate any of rustc's ordinary edges.
use super::*;
use rustc_hir::{self as hir, def::Res, Expr, ExprKind, LangItem, QPath};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in super::super) struct Sources {
    pub dest: Named,
    pub input: [Named; 2],
    pub some: bool,
    pub string: bool,
    pub expression: u32,
    pub inner: u32,
    #[serde(serialize_with = "locations")]
    pub moves: [Location; 2],
    #[serde(serialize_with = "locations")]
    pub stores: Vec<Location>,
}

#[derive(Clone)]
pub(super) struct Branch {
    inputs: Sources,
    condition: String,
    switches: Vec<Location>,
    entry: Location,
    binding: usize,
}

fn strip<'h>(e: &'h Expr<'h>) -> &'h Expr<'h> {
    match e.kind {
        ExprKind::DropTemps(inner) => strip(inner),
        ExprKind::Block(b, _) if b.stmts.is_empty() && b.expr.is_some() => strip(b.expr.unwrap()),
        _ => e,
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    fn input_path(&self, e: &Expr<'_>) -> Option<Named> {
        let e = strip(e);
        let ExprKind::Path(QPath::Resolved(None, path)) = e.kind else {
            return None;
        };
        let Res::Local(id) = path.res else {
            return None;
        };
        let mut matches = self.mir.args_iter().filter(|&l| {
            self.declaration(l)
                .is_some_and(|d| d.id == id && !d.mutable)
        });
        let l = matches.next()?;
        if matches.next().is_some()
            || self.exposed.contains(&l)
            || self.shadowed.contains(&l)
            || e.span.from_expansion()
        {
            return None;
        }
        self.named(Place::from(l))
    }

    fn comparison_split(
        &self,
        test: &Expr<'_>,
    ) -> Option<(Location, BasicBlock, BasicBlock, String)> {
        let ExprKind::Binary(op, l, r) = test.kind else {
            return None;
        };
        let left = self.input_path(l)?;
        let right = self.input_path(r)?;
        let (bin, sign) = match op.node {
            hir::BinOpKind::Eq => (BinOp::Eq, "=="),
            hir::BinOpKind::Ne => (BinOp::Ne, "!="),
            _ => return None,
        };
        let mut candidates = self.reachable.iter().filter_map(|&split| {
            let TerminatorKind::SwitchInt { discr, targets } = self.term(split)? else {
                return None;
            };
            let name = discr.place()?.as_local()?;
            let &[assign] = self.definitions.get(&name)?.as_slice() else {
                return None;
            };
            let (target, Rvalue::BinaryOp(actual, ops)) = self.assignment(assign)? else {
                return None;
            };
            if target.as_local() != Some(name)
                || *actual != bin
                || assign.successor_within_block() != split
                || self.mir.source_info(assign).span != test.span
            {
                return None;
            }
            for (operand, input, path) in [(&ops.0, &left, l), (&ops.1, &right, r)] {
                let tmp = operand.place()?.as_local()?;
                let &[at] = self.definitions.get(&tmp)?.as_slice() else {
                    return None;
                };
                let (to, Rvalue::Use(Operand::Copy(from))) = self.assignment(at)? else {
                    return None;
                };
                if from.as_local() != Some(input.id.local)
                    || to.as_local() != Some(tmp)
                    || !self.mir.local_decls[tmp].ty.is_bool()
                    || self.exposed.contains(&tmp)
                    || at.block != split.block
                    || at.statement_index >= assign.statement_index
                    || self.mir.source_info(at).span != path.span
                {
                    return None;
                }
            }
            Some((
                split,
                targets.target_for_value(1),
                targets.target_for_value(0),
                format!("{} {sign} {}", left.name, right.name),
            ))
        });
        let one = candidates.next()?;
        candidates.next().is_none().then_some(one)
    }

    fn break_entry(
        &self,
        test: &Expr<'_>,
        moves: [Location; 2],
    ) -> Option<(String, Location, Vec<Location>)> {
        use hir::BinOpKind::{And, Or};
        let test = strip(test);
        let (sites, entry, skip, condition) = match test.kind {
            ExprKind::Binary(op, l, r) if matches!(op.node, And | Or) => {
                let (a, yes, no, left) = self.split_bool(l)?;
                let (b, also, other, right) = self.split_bool(r)?;
                let sign = if op.node == And {
                    if yes != b.block || no != other {
                        return None;
                    }
                    "&&"
                } else {
                    if no != b.block || yes != also {
                        return None;
                    }
                    "||"
                };
                if !a.dominates(b, self.mir.basic_blocks.dominators()) {
                    return None;
                }
                (
                    vec![a, b],
                    also,
                    other,
                    format!("{left} {sign} {right} is true"),
                )
            }
            ExprKind::Binary(..) => {
                let (a, yes, no, condition) = self.comparison_split(test)?;
                (vec![a], yes, no, condition)
            }
            ExprKind::Unary(hir::UnOp::Not, x) => {
                let (a, yes, no, name) = self.split_bool(x)?;
                (vec![a], no, yes, format!("{name} is false"))
            }
            _ => {
                let (a, yes, no, name) = self.split_bool(test)?;
                (vec![a], yes, no, format!("{name} is true"))
            }
        };
        let head = entry.start_location();
        if entry == skip
            || !self.forces_test(START_BLOCK, sites[0].block)
            || self
                .prev
                .get(&head)?
                .iter()
                .any(|&q| self.real_edge(q, head) && !sites.contains(&q))
            || moves.iter().any(|&q| {
                !head.dominates(q, self.mir.basic_blocks.dominators())
                    || !self.repeats_test(q, head)
                    || self.repeats_test(q, skip.start_location())
            })
        {
            return None;
        }
        // Every ordinary path from the selected edge has to take one
        // of the two moves, including the two short-circuit routes.
        let mut work = vec![head];
        let mut seen = BTreeSet::new();
        while let Some(q) = work.pop() {
            if moves.contains(&q) || !seen.insert(q) {
                continue;
            }
            let mut successors = self
                .next
                .get(&q)?
                .iter()
                .copied()
                .filter(|&v| self.real_edge(q, v) && !self.mir[v.block].is_cleanup)
                .peekable();
            successors.peek()?;
            for v in successors {
                if seen.contains(&v) && self.repeats_test(q, v) {
                    return None;
                }
                work.push(v);
            }
        }
        Some((condition, head, sites))
    }

    fn branch_inputs(&self, group: &[&Proven], e: &Expr<'tcx>) -> Option<Branch> {
        if e.span.from_expansion() {
            return None;
        }
        let ExprKind::If(test, yes, None) = e.kind else {
            return None;
        };
        let ExprKind::Block(body, _) = yes.kind else {
            return None;
        };
        let [stmt] = body.stmts else { return None };
        let hir::StmtKind::Semi(jump) = stmt.kind else {
            return None;
        };
        let ExprKind::Break(target, Some(value)) = jump.kind else {
            return None;
        };
        let stores: Vec<_> = group
            .iter()
            .filter(|q| matches!(q.fact(), Fact::Store { .. }))
            .copied()
            .collect();
        let first = *stores.first()?;
        let Fact::Store {
            dest,
            origin,
            stored: None,
            iterator: false,
        } = first.fact()
        else {
            return None;
        };
        let some = matches!(origin, Some(StoreOrigin::Aggregate { .. }));
        let binding = first.execution.pending_let?;
        if !dest.id.projection.is_empty() || group.len()<=stores.len()
            || group.iter().any(|p|p.execution.pending_let!=Some(binding)
                || !matches!(&p.fact,Fact::Handoff{delivery} if !delivery.source_side && delivery.mode==Pass::Move
                    && matches!(&delivery.destination,Recipient::Binding{root,..} if root==&dest.id))
                    && p.fact()!=first.fact()){
            return None
        }
        let at = |q: &&Proven| match q.domain.witness {
            MarkWitness::Point(Cut::At(loc))
                if value.span.contains(self.mir.source_info(loc).span) =>
            {
                Some(loc)
            }
            _ => None,
        };
        let mut writes = stores.iter().map(at).collect::<Option<Vec<_>>>()?;
        writes.sort();
        writes.dedup();
        let (inner, slot) = if some {
            let [store] = writes.as_slice() else {
                return None;
            };
            let ExprKind::Call(_, [expr]) = value.kind else {
                return None;
            };
            if !matches!(
                self.tcx.hir_node(target.target_id.ok()?),
                hir::Node::Block(_)
            ) {
                return None;
            }
            let (place, Rvalue::Aggregate(kind, fields)) = self.assignment(*store)? else {
                return None;
            };
            let AggregateKind::Adt(def, tag, _, _, None) = **kind else {
                return None;
            };
            let [Operand::Move(tmp)] = fields.raw.as_slice() else {
                return None;
            };
            if place.as_local() != Some(dest.id.local)
                || self.mir.source_info(*store).span != value.span
                || !self.tcx.is_lang_item(
                    self.tcx.adt_def(def).variant(tag).def_id,
                    LangItem::OptionSome,
                )
            {
                return None;
            }
            (expr, tmp.as_local()?)
        } else {
            if !matches!(origin, None | Some(StoreOrigin::OwnedString))
                || writes.len() != 2
                || !matches!(
                    self.tcx.hir_node(target.target_id.ok()?),
                    hir::Node::Expr(Expr {
                        kind: ExprKind::Loop(..),
                        ..
                    })
                )
            {
                return None;
            }
            (value, dest.id.local)
        };
        let ExprKind::If(_, left, Some(right)) = inner.kind else {
            return None;
        };
        let input = [self.input_path(left)?, self.input_path(right)?];
        if input[0].id == input[1].id || self.exposed.contains(&slot) {
            return None;
        }
        let defs = self.definitions.get(&slot)?;
        if defs.len() != 2 {
            return None;
        }
        let supply = |side: usize, arm: &Expr<'_>| {
            defs.iter().copied().find(|&q| {
                matches!(self.assignment(q),Some((to,Rvalue::Use(Operand::Move(from)))) if
                    to.as_local()==Some(slot) && from.as_local()==Some(input[side].id.local))
                    && arm.span.contains(self.mir.source_info(q).span)
                    && self.reachable.contains(&q)
                    && !self.mir[q.block].is_cleanup
                    && if some {
                        self.forces_test(q.block, writes[0].block)
                    } else {
                        writes.contains(&q)
                    }
            })
        };
        let moves = [supply(0, left)?, supply(1, right)?];
        if self.repeats_test(moves[0], moves[1])
            || self.repeats_test(moves[1], moves[0])
            || group
                .iter()
                .filter(|p| matches!(p.fact(), Fact::Handoff { .. }))
                .any(|p| {
                    !p.route.first().is_some_and(|q| moves.contains(q))
                        || !p.route.last().is_some_and(|q| writes.contains(q))
                })
        {
            return None;
        }
        let (condition, entry, switches) = self.break_entry(test, moves)?;
        let inputs = Sources {
            dest: dest.clone(),
            input,
            some,
            string: self.mir.local_decls[slot]
                .ty
                .ty_adt_def()
                .is_some_and(|d| self.tcx.is_lang_item(d.did(), LangItem::String)),
            expression: e.hir_id.local_id.as_u32(),
            inner: inner.hir_id.local_id.as_u32(),
            moves,
            stores: writes,
        };
        Some(Branch {
            inputs,
            condition,
            switches,
            binding,
            entry,
        })
    }

    pub(super) fn common_break_inputs(&self, proofs: &mut [Proven]) {
        let mut groups = BTreeMap::<(Local, usize), Vec<usize>>::new();
        for (i, p) in proofs.iter().enumerate() {
            let Some(end) = p.execution.pending_let else {
                continue;
            };
            let local = match p.fact() {
                Fact::Handoff { delivery } if !delivery.source_side => {
                    match &delivery.destination {
                        Recipient::Binding { root, .. } => root.local,
                        _ => continue,
                    }
                }
                Fact::Store { dest, .. } if dest.id.projection.is_empty() => dest.id.local,
                _ => continue,
            };
            groups.entry((local, end)).or_default().push(i);
        }
        for ids in groups.values() {
            let owner = self
                .tcx
                .local_def_id_to_hir_id(self.mir.source.def_id().expect_local())
                .owner;
            for n in self.tcx.hir_owner_nodes(owner).nodes.iter() {
                let hir::Node::Expr(e) = n.node else { continue };
                let ExprKind::If(_, arm, None) = e.kind else {
                    continue;
                };
                let selected:Vec<_>=ids.iter().copied().filter(|&i|{
                    matches!(proofs[i].domain.witness,MarkWitness::Point(Cut::At(at)) if arm.span.contains(self.mir.source_info(at).span))
                }).collect();
                let group: Vec<_> = selected.iter().map(|&i| &proofs[i]).collect();
                if !group
                    .iter()
                    .any(|p| matches!(p.fact(), Fact::Handoff { .. }))
                {
                    continue;
                }
                let Some(b) = self.branch_inputs(&group, e) else {
                    continue;
                };
                self.describe_reads(&b, proofs);
                b.describe_moves(proofs);
                for i in selected {
                    if matches!(proofs[i].fact(), Fact::Store { .. }) {
                        proofs[i].execution.break_plan = Some(Box::new(b.clone()));
                    }
                }
            }
        }
    }
}

// Occurrences for the two incoming values can be reserved separately.
// Require the final mark to carry the complete, verified store group
// before joining the transfers. A separate arm keeps its own proof.
pub(in super::super) fn join(
    proofs: &mut Vec<Proven>,
    first: usize,
    nodes: &[roxmltree::Node<'_, '_>],
) {
    let mut remove = BTreeMap::new();
    for i in first..proofs.len() {
        if remove.contains_key(&i) {
            continue;
        }
        let Some(b) = proofs[i].execution.break_plan.take() else {
            continue;
        };
        let p = &proofs[i];
        if !nodes
            .get(p.node)
            .is_some_and(|n| n.attribute("data-rv-event") == Some("staged_init"))
        {
            continue;
        }
        let mut writes = BTreeSet::new();
        let mut group = vec![];
        let mut inputs = vec![];
        let complete=proofs.iter().enumerate().skip(first).filter(|(_,q)|q.node==p.node).all(|(k,q)|{
            let MarkWitness::Point(Cut::At(site))=q.domain.witness else{return false};
            if p.domain.body!=q.domain.body || !b.inputs.stores.contains(&site){return false}
            group.push(k);
            if q.fact()==p.fact(){writes.insert(site);return true}
            if matches!(q.fact(),Fact::Handoff{delivery:d} if !d.source_side && d.mode==Pass::Move
                && matches!(&d.destination,Recipient::Binding{root,..} if root==&b.inputs.dest.id)
                && q.route.first().is_some_and(|m|b.inputs.moves.contains(m)) && q.route.last()==Some(&site)){
                inputs.push(k);
                return true
            }
            false
        });
        let Some(&next) = inputs.first() else {
            continue;
        };
        if !complete || group[0] != i || writes.len() != b.inputs.stores.len() {
            continue;
        }
        let witness = if b.inputs.some {
            MarkWitness::Point(Cut::At(b.inputs.stores[0]))
        } else {
            MarkWitness::Union(
                b.inputs
                    .moves
                    .iter()
                    .map(|&q| MarkWitness::Point(Cut::At(q)))
                    .collect(),
            )
        };
        let evidence = format!(
            "conditional receipt of {:?} on L{} from {:?} at {:?}, entry {:?}, switches {:?}",
            b.inputs.dest.id, b.binding, b.inputs.input, b.inputs.moves, b.entry, b.switches
        );
        let store = &mut proofs[i];
        store.arm = None;
        store.cue = None;
        store.execution.branch_description = Some(Box::new(b.description()));
        store.domain.witness = witness.clone();
        store.evidence.push_str(&format!("; {evidence}"));
        let p = &mut proofs[next];
        let Fact::Handoff { delivery } = std::mem::replace(
            &mut p.fact,
            Fact::BreakInputs {
                alternatives: Box::new(b.inputs),
                deliveries: vec![],
            },
        ) else {
            unreachable!()
        };
        let Fact::BreakInputs { deliveries, .. } = &mut p.fact else {
            unreachable!()
        };
        deliveries.push(*delivery);
        p.domain.witness = witness;
        p.execution = Execution::default();
        p.cue = None;
        p.arm = None;
        p.context.clear();
        p.route.clear();
        p.evidence = evidence;
        for k in group {
            if k != i && k != next {
                remove.insert(k, next);
            }
        }
    }
    for (i, next) in remove.into_iter().rev() {
        if let Fact::Handoff { delivery } = proofs.remove(i).fact {
            let Fact::BreakInputs { deliveries, .. } = &mut proofs[next].fact else {
                unreachable!()
            };
            deliveries.push(*delivery);
        }
    }
}

impl Branch {
    fn description(&self) -> BranchDescription {
        BranchDescription::BreakCondition {
            expression: self.inputs.expression,
            condition: self.condition.clone(),
            sites: self.switches.clone(),
        }
    }

    fn describe_moves(&self, proofs: &mut [Proven]) {
        for p in proofs {
            let MarkWitness::Point(Cut::At(q)) = p.domain.witness else {
                continue;
            };
            let Some(side) = self.inputs.moves.iter().position(|&m| m == q) else {
                continue;
            };
            let source = &self.inputs.input[side];
            let applies = match p.fact() {
                Fact::Consumed { source: x, .. } | Fact::Move { source: x, .. } => x == source,
                Fact::Handoff { delivery: d } => {
                    d.source_side && d.read == q && d.input.as_ref() == Some(&source.id)
                }
                _ => false,
            };
            if !applies {
                continue;
            }
            p.execution.branch_description = Some(Box::new(BranchDescription::Inner {
                expression: self.inputs.inner,
                yes: side == 0,
                negated: false,
            }));
            p.evidence.push_str(&format!(
                "; branch {} supplying the conditional receipt through {q:?}",
                side + 1
            ));
        }
    }
}

impl Compiler<'_, '_> {
    fn describe_reads(&self, b: &Branch, proofs: &mut [Proven]) {
        let dom = self.mir.basic_blocks.dominators();
        for i in 0..proofs.len() {
            let p = &proofs[i];
            let Fact::Copy {
                source,
                to: Destination::Unspecified,
                ..
            } = p.fact()
            else {
                continue;
            };
            let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
                continue;
            };
            if !b.entry.dominates(at, dom)
                || !self.forces_test(b.entry.block, at.block)
                || !self.mir.local_decls[source.id.local].ty.is_bool()
                || !b.inputs.moves.iter().all(|&q| at.dominates(q, dom))
            {
                continue;
            }
            let Some(prior) = proofs.iter().find_map(|q| {
                if q.node != p.node || q.fact() != p.fact() {
                    return None;
                }
                match q.domain.witness {
                    MarkWitness::Point(Cut::At(a))
                        if a != at
                            && a.dominates(b.entry, dom)
                            && self.forces_test(START_BLOCK, a.block) =>
                    {
                        Some(a)
                    }
                    _ => None,
                }
            }) else {
                continue;
            };
            let p = &mut proofs[i];
            p.execution.branch_description = Some(Box::new(b.description()));
            p.execution.copy_again = Some(prior);
            p.evidence.push_str(&format!(
                "; reread at {at:?} after {prior:?} under {}",
                b.condition
            ));
        }
    }
}
