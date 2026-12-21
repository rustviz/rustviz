//! A binding used by a match guard has two distinct instants.
//! Rust evaluates the guard through a borrowed view. A by-value
//! assignment runs on the successful edge only. The arm may exit
//! immediately, without reaching a trailing loop brace.
mod retry;
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{self as hir, ExprKind};

fn one<T>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let value = values.next()?;
    values.next().is_none().then_some(value)
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn guarded_transfers(
        &self,
        out: &mut [Proven],
        nodes: &[roxmltree::Node<'_, '_>],
        rows: &marks::Rows,
    ) {
        self.clone_retries(out, nodes, rows);
        let mut retries = Vec::new();
        let mut edits = Vec::new();
        let mut alternatives = Vec::new();
        let mut arguments = Vec::new();
        let mut restrictions = Vec::new();
        for (pidx, p) in out.iter().enumerate() {
            let Fact::Borrow {
                loan,
                usage: Some(BorrowUse::Guard { slot, binding }),
                ..
            } = p.fact()
            else {
                continue;
            };
            let MarkWitness::Point(Cut::At(start)) = p.domain.witness else {
                continue;
            };
            let LocalInfo::User(BindingForm::RefForGuard(dst)) =
                self.mir.local_decls[slot.local].local_info()
            else {
                continue;
            };
            let Some((tmp, Rvalue::Ref(_, BorrowKind::Shared, from))) = self.assignment(start)
            else {
                continue;
            };
            if tmp.as_local() != Some(slot.local) || PlaceId::new(self.tcx, *from) != loan.source.id
            {
                continue;
            }
            let Some(which) = p.execution.guard_attempt else {
                continue;
            };
            let hir::Node::Expr(expr) = self.tcx.hir_node(which.branch) else {
                continue;
            };
            let ExprKind::Match(_, arms, hir::MatchSource::Normal) = expr.kind else {
                continue;
            };
            let Some(arm) = arms.get(which.index) else {
                continue;
            };
            let Some(guard) = arm.guard else { continue };
            if guard.span.from_expansion() || arm.pat.span.from_expansion() {
                continue;
            }
            if let Some(arg) = self.guard_argument(slot.local, start, guard) {
                arguments.push((pidx, arg))
            }
            // The RefForGuard is shared even for a ref mut binding.
            // Ending that loan is independent of the language's guard
            // restriction on writing through that very binding.
            if from.as_local() == Some(*dst) && loan.source.ty == Category::MutRef {
                restrictions.push((pidx, start, binding.clone()));
                for (i, q) in out.iter().enumerate() {
                    let Fact::End { loan: released, .. } = &q.fact else {
                        continue;
                    };
                    let MarkWitness::Edge(a, z) = q.domain.witness else {
                        continue;
                    };
                    if loan != released
                        || !self.real_edge(a, z)
                        || !start.dominates(a, self.mir.basic_blocks.dominators())
                        || !guard.span.contains(self.mir.source_info(a).span)
                        || !matches!(self.term(a),Some(TerminatorKind::Call{target:Some(to),..}) if *to==z.block)
                    {
                        continue;
                    }
                    restrictions.push((i, start, binding.clone()));
                }
            }
            let Some(&(success, _)) = rows.get(&self.tcx.end_row_of(guard.span).0) else {
                continue;
            };
            // The same exact operand and actual (non-view) binding,
            // selected by the true edge of a test dominated by the view.
            let Some((at, edge, copy)) = one(self
                .definitions
                .get(dst)
                .into_iter()
                .flatten()
                .filter_map(|&at| {
                    let (to, Rvalue::Use(value)) = self.assignment(at)? else {
                        return None;
                    };
                    let (src, copy) = match value {
                        Operand::Move(src) => (src, false),
                        Operand::Copy(src) => (src, true),
                        _ => return None,
                    };
                    if to.as_local() != Some(*dst)
                        // Region inference gives the guard access
                        // and the eventual move distinct field regions.
                        // Check all projections and the erased field type.
                        || PlaceId::new(self.tcx, *src) != loan.source.id
                        || self.tcx.erase_and_anonymize_regions(src.ty(self.mir,self.tcx).ty)
                            != self.tcx.erase_and_anonymize_regions(from.ty(self.mir,self.tcx).ty)
                        || !self.reachable.contains(&at)
                        || !arm.pat.span.contains(self.mir.source_info(at).span)
                    {
                        return None;
                    }
                    let edge @ (switch, leg) = self.branch(at)?;
                    let TerminatorKind::SwitchInt { targets, discr } = self.term(switch)? else {
                        return None;
                    };
                    (discr.ty(self.mir, self.tcx).is_bool()
                        && targets.target_for_value(1) == leg.block
                        && targets.target_for_value(0) != leg.block
                        && self.real_edge(switch, leg)
                        && start.dominates(switch, self.mir.basic_blocks.dominators())
                        && self.straight(leg, at).is_some())
                    .then_some((at, edge, copy))
                }))
            else {
                continue;
            };
            let row = |p: &Proven, kind: &str| {
                nodes.get(p.node).is_some_and(|n| {
                    n.attribute("data-rv-kind") == Some("dot")
                        && n.attribute("data-rv-event")
                            .is_some_and(|a| a.split_whitespace().any(|v| v == kind))
                        && n.attribute("data-rv-line").and_then(|v| v.parse().ok()) == Some(success)
                })
            };
            let Some((end, finish)) = one(out.iter().enumerate().filter_map(|(i, q)| {
                let Fact::End { loan: released, .. } = q.fact() else {
                    return None;
                };
                let MarkWitness::Edge(a, z) = q.domain.witness else {
                    return None;
                };
                (loan == released
                    && a.block == at.block
                    && self.real_edge(a, z)
                    && self.straight(z, at).is_some())
                .then_some((i, q))
            })) else {
                continue;
            };
            let why=format!("; guard {which:?}, view {start:?} through {slot:?}, commit {edge:?} -> {at:?} at L{success}");
            if copy {
                // Require the guard view and its later copy to name the
                // same source alternative, binding and MIR operand.
                let Some((_, Some(n))) = self.or_binding(at) else {
                    continue;
                };
                if self.ref_alternative(start, slot.local) != Some(n) {
                    continue;
                }
                let Some(TerminatorKind::SwitchInt { targets, .. }) = self.term(edge.0) else {
                    continue;
                };
                let reject = (edge.0, targets.target_for_value(0).start_location());
                if !self.real_edge(reject.0, reject.1) || finish.arm != Some(edge) {
                    continue;
                }
                let Some(failed) = one(out.iter().enumerate().filter_map(|(i, q)| {
                    let Fact::End { loan: released, .. } = &q.fact else {
                        return None;
                    };
                    (released == loan
                        && q.arm == Some(reject)
                        && q.domain.witness == MarkWitness::Edge(reject.0, reject.1))
                    .then_some(i)
                })) else {
                    continue;
                };
                let mut push =
                    |i, passed| alternatives.push((i, why.clone(), (n, passed, start, at)));
                if p.cue.is_none() {
                    push(pidx, None);
                }
                push(failed, Some(false));
                push(end, Some(true));
                for (i, q) in out.iter().enumerate() {
                    if q.arm != Some(edge) || q.domain.witness != MarkWitness::Point(Cut::At(at)) {
                        continue;
                    }
                    match &q.fact {
                        Fact::Copy { source, .. } if source.id == loan.source.id => {
                            push(i, Some(true))
                        }
                        Fact::Handoff { delivery: d }
                            if d.read == at
                                && d.input.as_ref() == Some(&loan.source.id)
                                && matches!(&d.destination, Recipient::Binding{dest,..} if dest.id==PlaceId::local(*dst)) =>
                        {
                            push(i, Some(true))
                        }
                        _ => (),
                    }
                }
                continue;
            }
            if row(p, "move") && finish.node == p.node {
                if let Some(i) = self.retry_take(out, p, finish, edge, at) {
                    retries.push((i, why.clone()));
                }
            }
            let cue = Cue::GuardCommit {
                branch: which.branch.local_id.as_u32(),
                arm: which.index,
                view: start,
                at,
            };
            let eligible = |q: &Proven| q.arm == Some(edge) && q.cue.is_none();
            if !eligible(finish) {
                continue;
            }
            if from.as_local().is_some() && row(finish, "move") {
                for (i, q) in out.iter().enumerate() {
                    if matches!(&q.fact,Fact::Consumed{source,recipient:Some(d),replaced:false,..}
                        if source.id==loan.source.id && d.id==PlaceId::local(*dst))
                        && q.domain.witness == MarkWitness::Point(Cut::At(at))
                        && eligible(q)
                    {
                        edits.push((i, finish.node, why.clone(), cue.clone()));
                        edits.push((end, finish.node, why.clone(), cue.clone()));
                        for (j, r) in out.iter().enumerate() {
                            if r.node == finish.node
                                && eligible(r)
                                && r.domain.witness == q.domain.witness
                                && matches!(r.fact(), Fact::LastUse { .. })
                            {
                                edits.push((j, finish.node, why.clone(), cue.clone()));
                            }
                        }
                    }
                }
            }
            // A projected non-Copy reference can keep a potential
            // partial move at the join. The part was taken only on
            // this very decision, even when the join repeats it.
            if !from.projection.is_empty() && !matches!(arm.body.kind, ExprKind::Break(_, None)) {
                for (i, q) in out.iter().enumerate() {
                    if eligible(q)
                        && matches!(q.domain.witness,MarkWitness::Point(Cut::At(d)|Cut::AfterNormal(d)) if d==at)
                        && matches!(&q.fact, Fact::PartTaken { part, place, temporary: false, .. }
                            if part.id == loan.source.id && place.id == PlaceId::local(from.local))
                    {
                        edits.push((i, q.node, why.clone(), cue.clone()));
                        edits.push((end, finish.node, why.clone(), cue.clone()));
                    }
                }
            }
            // An immediate break can carry the guard loan end, field
            // move and receipt to the loop's common tail in the old
            // drawing. Require exact exit and drop targets already
            // present on the terminating edge, in the same columns.
            if !matches!(arm.body.kind, ExprKind::Break(_, None)) || from.projection.is_empty() {
                continue;
            }
            let Some((drop_id, drop)) = one(out.iter().enumerate().filter(|(_, q)| {
                let Fact::Drop { place, .. } = &q.fact else {
                    return false;
                };
                let MarkWitness::Point(Cut::At(d)) = q.domain.witness else {
                    return false;
                };
                place.id == PlaceId::local(*dst)
                    && d.block == at.block
                    && self.straight(at, d).is_some()
                    && row(q, "exit_path_drop")
            })) else {
                continue;
            };
            let Some((exit_id, exit)) = one(out.iter().enumerate().filter(|(_, q)| {
                let Fact::NoPayload { subject, .. } = &q.fact else {
                    return false;
                };
                let MarkWitness::Point(Cut::At(d)) = q.domain.witness else {
                    return false;
                };
                *subject == PlaceId::local(from.local)
                    && row(q, "exit_path_scope_end")
                    && q.arm == Some(edge)
                    && at.dominates(d, self.mir.basic_blocks.dominators())
            })) else {
                continue;
            };
            // Replays can ask twice at one physical mark. Redirect
            // every proof of this same step together before folding.
            if !eligible(drop) || !eligible(exit) {
                continue;
            }
            let stores = out
                .iter()
                .enumerate()
                .filter_map(|(i, q)| {
                    let Fact::Store {
                        dest,
                        stored: Some(s),
                        ..
                    } = &q.fact
                    else {
                        return None;
                    };
                    (dest.id == PlaceId::local(*dst)
                        && s.read == at
                        && s.input == loan.source.id
                        && q.domain.witness == MarkWitness::Point(Cut::At(at))
                        && eligible(q))
                    .then_some(i)
                })
                .collect::<Vec<_>>();
            let parts = out
                .iter()
                .enumerate()
                .filter_map(|(i, q)| {
                    let Fact::PartTaken {
                        part,
                        place,
                        temporary: false,
                        ..
                    } = &q.fact
                    else {
                        return None;
                    };
                    (part.id == loan.source.id
                        && place.id == PlaceId::local(from.local)
                        && q.domain.witness == MarkWitness::Point(Cut::AfterNormal(at))
                        && eligible(q))
                    .then_some(i)
                })
                .collect::<Vec<_>>();
            let one_mark = |v: &[usize]| {
                v.first()
                    .is_some_and(|&j| v.iter().all(|&k| out[j].node == out[k].node))
            };
            if !one_mark(&stores) || !one_mark(&parts) {
                continue;
            }
            for i in parts.into_iter().chain([end, exit_id]) {
                edits.push((i, exit.node, why.clone(), cue.clone()));
            }
            for i in stores.into_iter().chain([drop_id]) {
                edits.push((i, drop.node, why.clone(), cue.clone()));
            }
        }
        for (i, arg) in arguments {
            out[i].execution.guard_argument = Some(arg);
            let (long, short) = templates::render(&out[i]);
            if long.split_whitespace().count() > 25 || short.split_whitespace().count() > 25 {
                out[i].execution.guard_argument = None;
            }
        }
        for (i, start, binding) in restrictions {
            out[i].execution.guard_writes = Some((start, binding));
        }
        for (i, why, alt) in alternatives {
            // Group the release before the successful copy it permits
            // within this particular alternative. Other arms still
            // carry their own guard and their own loan.
            if alt.1 == Some(true) {
                out[i].order = (
                    0,
                    alt.0,
                    match out[i].fact() {
                        Fact::End { .. } => 0,
                        Fact::Copy { .. } => 1,
                        _ => 2,
                    },
                );
            }
            out[i].execution.guard_pattern = Some(alt);
            out[i].evidence.push_str(&why);
        }
        for (i, why) in retries {
            let q = &mut out[i];
            q.execution.pass_heading = Some(PassHeading::Where);
            let (text, brief) = templates::render(q);
            if [text, brief].iter().any(|s| s.split_whitespace().count() > 25) {
                q.execution.pass_heading = None;
            } else {
                q.evidence.push_str(&why);
                q.evidence.push_str("; separate length ranges on the same payload, full guard path retained");
            }
        }
        for (i, target, why, cue) in edits {
            let q = &mut out[i];
            q.node = target;
            if matches!(q.fact(), Fact::End { .. }) {
                q.order = (0, 0, 0)
            }
            q.cue = Some(cue);
            q.evidence.push_str(&why);
        }
    }

    pub(super) fn earlier_exit_moves(
        &self,
        out: &mut [Proven],
        nodes: &[roxmltree::Node<'_, '_>],
        rows: &marks::Rows,
    ) {
        for i in 0..out.len() {
            let p = &out[i];
            let Some(node) = nodes.get(p.node) else { continue };
            if node.attribute("data-rv-kind") != Some("dot")
                || !node.attribute("data-rv-event").is_some_and(|a| {
                    a.split_whitespace().any(|v| v == "exit_path_move")
                })
            {
                continue;
            }
            let Some(line) = node.attribute("data-rv-line").and_then(|v| v.parse().ok()) else {
                continue;
            };
            if let Some(prior) = p.transfer_before(out, self.tcx, self.mir, rows, line) {
                out[i].note_prior_transfer(prior);
            }
        }
    }
}

impl Proven {
    // The transfer and the loss of access must be witnessed at exactly
    // the same operand. Reuse this proof when layout reunites a folded
    // move with a separately placed scope end on its own exit.
    pub(in super::super) fn transfer_before(
        &self,
        out: &[Self],
        tcx: TyCtxt<'_>,
        mir: &Body<'_>,
        rows: &marks::Rows,
        exit: usize,
    ) -> Option<(usize, String)> {
        let Fact::Move { source, to: Destination::Unspecified, .. } = self.fact() else {
            return None;
        };
        let MarkWitness::Point(Cut::At(at)) = self.domain.witness else {
            return None;
        };
        let span = mir.source_info(at).span;
        if span.is_dummy() || span.from_expansion() {
            return None;
        }
        let &(line, _) = rows.get(&tcx.end_row_of(span).0)?;
        if line >= exit { return None; }
        let same = |q: &&Self| q.domain.body == self.domain.body && q.arm == self.arm;
        let name = one(out.iter().filter(same).filter_map(|q| {
            let Fact::Handoff { delivery: d } = &q.fact else { return None };
            let Recipient::Binding { dest, .. } = &d.destination else { return None };
            (d.read == at && d.mode == Pass::Move && d.source_side && d.input.as_ref() == Some(&source.id))
                .then(|| dest.name.clone())
        }))?;
        out.iter().filter(same).any(|q|
            matches!(q.fact(),Fact::Consumed{source:from,replaced:false,..}if from.id==source.id)
            && q.domain.witness == self.domain.witness
        ).then_some((line, name))
    }

    pub(in super::super) fn note_prior_transfer(&mut self, prior: (usize, String)) {
        let (line, name) = &prior;
        let MarkWitness::Point(Cut::At(at)) = self.domain.witness else { return };
        self.evidence.push_str(&format!(
            "; exit follows {at:?} transfer to {name} at L{line}"
        ));
        self.execution.prior_transfer = Some(prior);
    }
}

/// The guard slot itself is a reference. An explicit borrow of the
/// binding can be an unindexed loan through that slot, including
/// when no independent column exists for the guard's view.
#[derive(Serialize)]
pub(in super::super) struct PassedView {
    pub(in super::super) line: usize,
    #[serde(serialize_with = "location")]
    issue: Location,
    #[serde(serialize_with = "location")]
    call: Location,
    #[serde(serialize_with = "location")]
    returned: Location,
    region: u32,
}

impl Compiler<'_, '_> {
    fn guard_argument(
        &self,
        slot: Local,
        start: Location,
        guard: &hir::Expr<'_>,
    ) -> Option<PassedView> {
        let call = self.mir.terminator_loc(start.block);
        let TerminatorKind::Call {
            func,
            args,
            target: Some(target),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let (id, _) = func.const_fn_def()?;
        if !self.tcx.is_diagnostic_item(rustc_span::sym::mem_drop, id) {
            return None;
        }
        let [arg] = args.as_ref() else { return None };
        let Operand::Move(value) = arg.node else {
            return None;
        };
        let &[issue] = self.definitions.get(&value.as_local()?)?.as_slice() else {
            return None;
        };
        if issue.block != start.block
            || issue.statement_index <= start.statement_index
            || issue.successor_within_block() != call
        {
            return None;
        }
        let (dest, Rvalue::Ref(vid, BorrowKind::Shared, from)) = self.assignment(issue)? else {
            return None;
        };
        if *dest != value
            || from.local != slot
            || !matches!(from.projection[..], [ProjectionElem::Deref])
        {
            return None;
        }
        let ty::ReVar(r) = vid.kind() else {
            return None;
        };
        let region = r.as_u32();
        let returned = target.start_location();
        if !self.real_edge(call, returned)
            || !self.live_since(issue, self.issues.get(&issue).copied(), region, call)
            || self.raw.regions.get(&region)?.contains(&loc(returned))
        {
            return None;
        }
        let site = self.mir.source_info(call).span;
        let reference = self.mir.source_info(issue).span;
        if site.is_dummy()
            || site.from_expansion()
            || reference.from_expansion()
            || !guard.span.contains(site)
            || !site.contains(reference)
            || !reference.source_equal(arg.span)
        {
            return None;
        }
        // A direct student-written borrow, not a reborrow introduced
        // by argument coercion. Drop is identified by its DefId above.
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().expect_local())
            .owner;
        one(self
            .tcx
            .hir_owner_nodes(owner)
            .nodes
            .iter()
            .filter_map(|entry| {
                let hir::Node::Expr(e) = entry.node else {
                    return None;
                };
                let ExprKind::Call(_, [input]) = e.kind else {
                    return None;
                };
                (e.span.source_equal(site)
                    && input.span.source_equal(reference)
                    && matches!(
                        input.kind,
                        ExprKind::AddrOf(hir::BorrowKind::Ref, hir::Mutability::Not, _)
                    ))
                .then_some(())
            }))?;
        let &(line, _) = self.rows.get(&self.tcx.end_row_of(site).0)?;
        Some(PassedView {
            issue,
            call,
            returned,
            region,
            line,
        })
    }
}
