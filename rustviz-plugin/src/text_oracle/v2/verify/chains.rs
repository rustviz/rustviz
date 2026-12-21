//! Transitive receipts of call results. An unlabeled temporary isn't a
//! hole through which arbitrary expressions may be joined. Every arc
//! is a unique immediate operand or an explicit borrow of that slot.
use super::*;
type Link = (Location, Location, Vec<Location>, Fact);

impl<'tcx> Compiler<'_, 'tcx> {
    // In a recursively boxed expression an "outer" Box can be a
    // different call. Recover both independently moved operands of
    // the same constructor and their common immediate consumer.
    pub(super) fn boxed_fields(&self, p: &Proven) -> Option<[Location; 2]> {
        let Fact::Relay { mode: RelayMode::Packed { parts, how: Pass::Move },
            argument: 1, passed, .. } = p.fact() else { return None };
        let [Component::Variant { index, arity: 2, .. }] = parts.as_slice() else { return None };
        let &[from, build, call] = p.route() else { return None };
        let (slot, Rvalue::Aggregate(kind, operands)) = self.assignment(build)? else { return None };
        let new = self.tcx.get_diagnostic_item(rustc_span::sym::box_new)?;
        let constructor = |at| {
            let TerminatorKind::Call { func, destination, target: Some(next), .. } = self.term(at)?
            else { return None };
            (func.const_fn_def()?.0 == new && self.real_edge(at, next.start_location()) &&
                destination.ty(self.mir, self.tcx).ty.is_box()).then_some(*destination)
        };
        constructor(call)?;
        let TerminatorKind::Call { args, .. } = self.term(call)? else { return None };
        if operands.len() != 2 || args.len() != 1 || !matches!(args[0].node, Operand::Move(q) if q == *slot)
            || *passed != PlaceId::new(self.tcx, *slot) || self.consumer(build, *slot)? != call
            || self.component(kind, *index, operands.len())? != parts[0]
        { return None }
        let origin = |operand: &Operand<'tcx>| {
            let Operand::Move(src) = operand else { return None };
            let &[at] = self.definitions.get(&src.as_local()?)?.as_slice() else { return None };
            (constructor(at)? == *src && self.consumer(at, *src)? == build).then_some(at)
        };
        let mut fields = operands.iter();
        let origins = [origin(fields.next()?)?, origin(fields.next()?)?];
        (origins[0] != origins[1] && *origins.get(*index)? == from).then_some(origins)
    }

    pub(super) fn handoff(&self, call: Location) -> Option<Link> {
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(target),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if !self.real_edge(call, target.start_location())
            || self.mir.source_info(call).span.from_expansion()
        {
            return None;
        }
        let callee = self.callee(call, func)?;
        let mut slot = *destination;
        let mut route = vec![call];
        let mut parts = vec![];
        let mut read = None;
        let mut loan = None;
        let mut at = call;
        for _ in 0..16 {
            let l = slot.as_local()?;
            if l.index() <= self.mir.arg_count
                || self.mir.local_decls[l].is_user_variable()
                || self.raw.mir.names.contains_key(&l.as_u32())
                || self.definitions.get(&l)?.as_slice() != [at]
            {
                return None;
            }
            if let Some(next) = self.consumer(at, slot) {
                if route.contains(&next) {
                    return None;
                }
                route.push(next);
                if let Some(TerminatorKind::Call { func, args, .. }) = self.term(next) {
                    if self.invocation(next, func)
                        || self.mir.source_info(next).span.from_expansion()
                    {
                        return None;
                    }
                    let (i, arg) = args
                        .iter()
                        .enumerate()
                        .find(|(_, a)| a.node.place() == Some(slot))?;
                    let how = read.unwrap_or(self.passing(&arg.node)?);
                    let receiver = self.callee(next, func)?;
                    let mode = if let Some((kind, deref)) = loan {
                        RelayMode::Lent { kind, deref }
                    } else if parts.is_empty() {
                        RelayMode::Direct(how)
                    } else {
                        RelayMode::Packed { parts, how }
                    };
                    return Some((
                        target.start_location(),
                        next,
                        route,
                        Fact::Relay {
                            mode,
                            callee,
                            receiver,
                            argument: i + 1,
                            passed: PlaceId::new(self.tcx, slot),
                        },
                    ));
                }
                let (out, rvalue) = self.assignment(next)?;
                let op = match rvalue {
                    Rvalue::Aggregate(k, args) if loan.is_none() => {
                        let (i, op) = args
                            .iter()
                            .enumerate()
                            .find(|(_, a)| a.place() == Some(slot))?;
                        parts.insert(0, self.component(k, i, args.len())?);
                        op
                    }
                    Rvalue::Use(op) if op.place() == Some(slot) => op,
                    _ => return None,
                };
                if read.is_none() {
                    read = Some(self.passing(op)?);
                }
                at = next;
                slot = *out;
            } else {
                if at != call || loan.is_some() {
                    return None;
                }
                // A receiver reborrow supplies a different value to
                // the consuming call. Don't assert a move of the result.
                let mut next = target.start_location();
                for _ in 0..32 {
                    if self.assignment(next).is_some() {
                        break;
                    }
                    if !matches!(
                        self.mir[next.block]
                            .statements
                            .get(next.statement_index)?
                            .kind,
                        StatementKind::StorageLive(_)
                            | StatementKind::StorageDead(_)
                            | StatementKind::Nop
                    ) {
                        return None;
                    }
                    next = next.successor_within_block();
                }
                self.run(call, next)?;
                let (q, Rvalue::Ref(_, kind, p)) = self.assignment(next)? else {
                    return None;
                };
                if p.local != l {
                    return None;
                }
                let deref = match &p.projection[..] {
                    [] => false,
                    [ProjectionElem::Deref] if slot.ty(self.mir, self.tcx).ty.is_ref() => true,
                    _ => return None,
                };
                let mode = match kind {
                    BorrowKind::Shared => LoanKind::Shared,
                    BorrowKind::Mut {
                        kind: MutBorrowKind::Default,
                    } => LoanKind::Mutable,
                    BorrowKind::Mut {
                        kind: MutBorrowKind::TwoPhaseBorrow,
                    } if self.activated_input(next, *q) => LoanKind::Mutable,
                    _ => return None,
                };
                loan = Some((mode, deref));
                route.push(next);
                slot = *q;
                at = next;
            }
        }
        None
    }

    pub(super) fn nested_calls(
        &self,
        proofs: &mut Vec<Proven>,
        wanted: &BTreeSet<Location>,
        nodes: &[roxmltree::Node<'_, '_>],
    ) {
        let mut spoken = Self::result_calls(proofs);
        let mut anchors = BTreeMap::new();
        let mut temporary_calls = BTreeSet::new();
        // Only calls actually identified by an existing proof may
        // anchor the next link. A sibling's unverified icon cannot.
        for p in proofs.iter() {
            if p.capture.is_some() {
                continue;
            }
            let Some(&n) = nodes.get(p.node) else {continue};
            let priority = match n.attribute("data-rv-kind") {
                Some("fn") => 0,
                Some("call") => 1,
                Some("arrow") => 2,
                Some("dot") if matches!(p.fact, Fact::Activate { .. }) => 3,
                _ => continue,
            };
            let mut calls = p.route.clone();
            if let MarkWitness::Edge(at, _) | MarkWitness::Point(Cut::AfterNormal(at)) =
                p.domain.witness
            {
                calls.push(at);
            }
            if let Fact::Result {
                via: ResultPath::WithInputs { first, second, .. },
                ..
            } = &p.fact
            {
                calls.push(first.call);
                calls.extend(second.iter().map(|s| s.call));
            }
            for at in calls {
                if !matches!(self.term(at), Some(TerminatorKind::Call { .. })) {
                    continue;
                }
                let key = (priority, p.node);
                if matches!(
                    p.fact,
                    Fact::Result {
                        via: ResultPath::Temporary,
                        ..
                    }
                ) {
                    temporary_calls.insert(at);
                }
                if anchors.get(&at).is_none_or(|(k, _, _, _)| *k > key) {
                    let main = match p.domain.witness {
                        MarkWitness::Edge(a, _) => a,
                        MarkWitness::Point(c) => origin(c),
                        _ => continue,
                    };
                    anchors.insert(at, (key, p.domain.clone(), p.order, main));
                }
            }
        }
        let mut arcs = BTreeMap::new();
        for &at in wanted.union(&temporary_calls) {
            if let Some(link) = self.handoff(at) {
                arcs.insert(at, link);
            }
        }
        // A nested call may have no icon of its own. Propagate an
        // anchor only along the certified chain, never by row.
        for _ in 0..16 {
            let mut changed = false;
            for (&at, (_, to, _, _)) in &arcs {
                if !anchors.contains_key(&at) {
                    if let Some(a) = anchors.get(to).cloned() {
                        anchors.insert(at, a);
                        changed = true
                    }
                } else if !anchors.contains_key(to) {
                    let a = anchors[&at].clone();
                    anchors.insert(*to, a);
                    changed = true
                }
            }
            if !changed {
                break;
            }
        }
        let mut adjusted = BTreeSet::new();
        let original = proofs.len();
        for (call, (normal, to, route, fact)) in arcs {
            if !wanted.contains(&call) || !spoken.insert(call) {
                continue;
            }
            let Some(((_, node), mut domain, mut key, main)) = anchors.get(&call).cloned() else {
                continue;
            };
            // Position a nested receipt on the same mark, preserving
            // the relative order of every original participant.
            const CENTER: usize = 1 << 20;
            let Some(offset) = self
                .run(call, main)
                .and_then(|steps| CENTER.checked_sub(steps))
                .or_else(|| self.run(main, call).map(|steps| CENTER + steps))
            else {
                continue;
            };
            if offset >= CENTER * 2 {
                continue;
            }
            adjusted.insert(node);
            key.2 = key.2 * CENTER * 2 + offset;
            let arm = self.branch(call);
            let context = vec![Cut::OnEdge(call, normal), Cut::At(to)];
            let evidence = route
                .iter()
                .map(|&at| format!("{at:?} {}", self.raw.mir.steps[&loc(at)].stmt))
                .collect::<Vec<_>>()
                .join(" → ");

            domain.witness = MarkWitness::Edge(call, normal);
            proofs.push(Proven {
                execution:Default::default(),
                last_read: None,
                contrast: None,
                both: None,
                approach: None,
                node,
                route,
                domain,
                fact,
                order: key,
                evidence,
                arm,
                context,
                departure: None,
                cue: arm.and_then(|(a, b)| self.cue(a, b)),
                expansion: None,
                capture: None,
            });
        }
        for p in &mut proofs[..original] {
            if adjusted.contains(&p.node) {
                p.order.2 = (p.order.2 * 2 + 1) * (1 << 20);
            }
        }
    }
}

impl Compiler<'_, '_> {
    // A receiver's activation dot can identify an input call but
    // cannot host another participant's transfer. Give that result
    // its own call icon using the actual producer's source span.
    pub(super) fn relay_marks(
        &self,
        proofs: &mut Vec<Proven>,
        nodes: &[roxmltree::Node<'_, '_>],
        extra: &mut marks::Extra<'_>,
    ) {
        use crate::row_space::RowOf;
        proofs.retain_mut(|p| {
            let Fact::Relay { callee, .. } = &p.fact else {
                return true;
            };
            if !matches!(nodes.get(p.node).and_then(|n| n.attribute("data-rv-kind")),Some("dot"|"arrow")) {
                return true;
            }
            let MarkWitness::Edge(call, normal) = p.domain.witness else {
                return false;
            };
            // A method receipt may begin at a unique receiver definition
            // before the call. Require the entire def-use chain to agree,
            // then attach its result at the call, never at the receiver arrow.
            let receiver=matches!(&p.fact,Fact::Relay{mode:RelayMode::Method{..}|RelayMode::Reborrow{..},..})
                && p.route.contains(&call) && p.route.windows(2).all(|w|self.run(w[0],w[1]).is_some());
            if !self.real_edge(call, normal) || (p.route.first() != Some(&call) && !receiver) {
                return false;
            }
            let row = self
                .tcx
                .row_of(self.mir.source_info(call).span.source_callsite())
                .0;
            let Some(node) = extra.reserve(
                p.domain.body.def_index(),
                call,
                row,
                "fn",
                "input",
                callee.clone(),
            ) else {
                return false;
            };
            p.node = node;
            p.domain.mark = MarkRef::Operand(call);
            true
        })
    }
}
