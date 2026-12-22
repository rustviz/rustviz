//! The incoming edge of the fallback arm can still carry events for a
//! reference belonging to the first pattern. Prove its retirement before
//! entering the fallback. The arm name alone cannot place the binding.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{self as hir, ExprKind};

#[derive(Clone, Copy, Serialize)]
pub(in super::super) struct Departure {
    pub(in super::super) line: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    acquisition: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shared_end: Option<usize>,
    branch: u32,
    negated: bool,
    #[serde(serialize_with = "location")]
    view: Location,
    #[serde(serialize_with = "location")]
    test: Location,
    #[serde(serialize_with = "location")]
    yes: Location,
    #[serde(serialize_with = "location")]
    no: Location,
    #[serde(serialize_with = "location")]
    success: Location,
    #[serde(serialize_with = "location")]
    failure: Location,
    #[serde(serialize_with = "location")]
    fallback: Location,
}

fn single<T>(mut a: impl Iterator<Item = T>) -> Option<T> {
    let first = a.next()?;
    a.next().is_none().then_some(first)
}

impl Compiler<'_, '_> {
    fn departing_guard(&self, p: &Proven, rows: &marks::Rows) -> Option<(Named, Departure)> {
        let Fact::Borrow {
            loan,
            usage: Some(BorrowUse::Guard { slot, .. }),
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(view)) = p.domain.witness else {
            return None;
        };
        let LocalInfo::User(BindingForm::RefForGuard(dst)) =
            self.mir.local_decls[slot.local].local_info()
        else {
            return None;
        };
        let (tmp, Rvalue::Ref(_, BorrowKind::Shared, from)) = self.assignment(view)? else {
            return None;
        };
        if from.as_local() != Some(*dst)
            || tmp.as_local() != Some(slot.local)
            || loan.source.id != PlaceId::local(*dst)
            || loan.source.ty != Category::MutRef
        {
            return None;
        }
        let which = p.execution.guard_attempt?;
        let hir::Node::Expr(expr) = self.tcx.hir_node(which.branch) else {
            return None;
        };
        let ExprKind::Match(_, [arm, other], hir::MatchSource::Normal) = expr.kind else {
            return None;
        };
        let guard = arm.guard?;
        if which.index != 0
            || !matches!(other.pat.kind, hir::PatKind::Wild)
            || other.guard.is_some()
            || [guard.span, arm.pat.span, arm.body.span, other.body.span]
                .iter()
                .any(|s| s.from_expansion() || s.is_dummy())
            || !arm.pat.span.contains(self.mir.source_info(view).span)
            || !arm
                .pat
                .span
                .contains(self.mir.local_decls[*dst].source_info.span)
        {
            return None;
        }
        let line = rows.get(&self.tcx.end_row_of(guard.span).0)?.0;
        let block = matches!(guard.kind, ExprKind::Block(..));
        let (test, yes, no, negated) = if block {
            // The guard expression can branch internally. Its *result*
            // switch carries the whole block span. Only its two exits
            // can decide whether the binding goes into the arm.
            let (test, [no, yes]) = self.guard_switch(guard)?;
            if self.tcx.row_of(guard.span) == self.tcx.end_row_of(guard.span)
                || !self.prefix(view, test)
            {
                return None;
            }
            (test, yes, no, false)
        } else {
            if self.tcx.row_of(guard.span) != self.tcx.end_row_of(guard.span) {
                return None;
            }
            let (operand, negated) = match guard.kind {
                ExprKind::Unary(hir::UnOp::Not, e) => (e, true),
                _ => (guard, false),
            };
            if !matches!(operand.kind, ExprKind::MethodCall(..)) {
                return None;
            }
            // The call writes the exact bool being tested. A negated call
            // in this lowering reverses the switch edges, without an extra
            // assignment. Reject any other lowering or short circuit.
            let (test, yes, no) = single(self.mir.basic_blocks.iter_enumerated().filter_map(
                |(bb, b)| {
                    let call = self.mir.terminator_loc(bb);
                    let TerminatorKind::Call {
                        destination,
                        target: Some(target),
                        ..
                    } = self.term(call)?
                    else {
                        return None;
                    };
                    let test = target.start_location();
                    let TerminatorKind::SwitchInt { discr, targets } = self.term(test)? else {
                        return None;
                    };
                    if b.is_cleanup
                        || !discr.ty(self.mir, self.tcx).is_bool()
                        || discr.place()? != *destination
                        || destination.as_local().is_none()
                        || ![call, test]
                            .iter()
                            .all(|&at| self.mir.source_info(at).span.source_equal(operand.span))
                        || !self.normal_step(call, test)
                    {
                        return None;
                    }
                    let yes = targets
                        .target_for_value(u128::from(!negated))
                        .start_location();
                    let no = targets
                        .target_for_value(u128::from(negated))
                        .start_location();
                    (yes != no && self.real_edge(test, yes) && self.real_edge(test, no))
                        .then_some((test, yes, no))
                },
            ))?;
            self.run(view, test)?;
            (test, yes, no, negated)
        };
        let ends = scope_exit::storage_ends(self.mir, *dst);
        if ends.len() != 2 {
            return None;
        }
        let success = self.guard_retirement(yes, &ends)?;
        let failure = self.guard_retirement(no, &ends)?;
        let span = self.mir.source_info(success).span;
        if success == failure
            || !span.source_equal(self.mir.source_info(failure).span)
            || !arm.body.span.contains(span)
            || rows.get(&self.tcx.row_of(span).0)?.0 <= line
            || !ends.iter().all(|&at| self.prefix(view, at))
        {
            return None;
        }
        let entered = self
            .next
            .keys()
            .copied()
            .filter(|&at| {
                let span = self.mir.source_info(at).span;
                !self.mir.basic_blocks[at.block].is_cleanup
                    && !span.is_dummy()
                    && !span.is_empty()
                    && other.body.span.contains(span)
            })
            .collect();
        let fallback = self.guard_retirement(failure, &entered)?;
        Some((
            loan.source.clone(),
            Departure {
                line,
                acquisition: if block {
                    Some(rows.get(&self.tcx.row_of(arm.pat.span).0)?.0)
                } else {
                    None
                },
                branch: which.branch.local_id.as_u32(),
                shared_end: None,
                negated,
                view,
                test,
                yes,
                no,
                success,
                failure,
                fallback,
            },
        ))
    }

    pub(super) fn guard_departures(
        &self,
        out: &mut [Proven],
        nodes: &[roxmltree::Node<'_, '_>],
        extra: &marks::Extra<'_>,
    ) {
        let mut edits = Vec::new();
        let mut transfers = Vec::new();
        let mut pending = Vec::new();
        for p in out.iter() {
            let Some((name, d)) = self.departing_guard(p, extra.rows) else {
                continue;
            };
            if d.acquisition.is_some() {
                // The physical acquisition can be the only dot available
                // for the failure edge. First prove it is this guard's own
                // terminal edge. Do not change any words until placement.
                if let Some(i) = single(out.iter().enumerate().filter_map(|(i,q)| {
                    (q.domain.body == p.domain.body
                        && q.domain.view == View::Borrowck
                        && q.domain.mark == MarkRef::Operand(d.test)
                        && q.arm == Some((d.test,d.no))
                        && q.domain.witness == MarkWitness::Edge(d.test,d.no)
                        && matches!(q.fact(),Fact::DirectLimit {holder,limit:ReferenceLimitKind::Branch,exposed:false,..} if *holder==name)
                        && q.cue().is_none() && q.execution.guard_exits.is_none()
                        && q.execution.phrase.is_none() && q.execution.early_exits.is_empty()).then_some(i)
                })) {
                    pending.push((i,d));
                }
            }
            let Some(hash) = nodes
                .get(p.node())
                .and_then(|n| n.attribute("data-hash"))
                .and_then(|s| s.parse::<u64>().ok())
            else {
                continue;
            };
            let here = |q: &Proven| {
                nodes.get(q.node()).is_some_and(|n| {
                    n.attribute("data-hash").and_then(|s| s.parse().ok()) == Some(hash)
                })
            };
            // A dot can be proposed through both an explicit event and
            // an inferred end. Require one physical endpoint per outcome
            // and qualify every proof which survives consolidation.
            let ends = |target, at| {
                let mut matched = BTreeMap::<usize, Vec<usize>>::new();
                for (i, q) in out.iter().enumerate() {
                    if here(q)
                        && q.arm == Some((d.test, target))
                        && q.execution.guard_exits.is_none()
                        && q.domain.witness == MarkWitness::Point(Cut::At(at))
                        && q.cue().is_none()
                        && q.execution.phrase.is_none()
                        && q.execution.early_exits.is_empty()
                        && matches!(q.fact(), Fact::StorageEnd {place,initialized:Some(true),parameter:false} if *place == name)
                    {
                        matched.entry(q.node()).or_default().push(i);
                    }
                }
                single(matched.into_iter())
            };
            let (Some((yes, _)), Some((no, failures))) =
                (ends(d.yes, d.success), ends(d.no, d.failure))
            else {
                continue;
            };
            let failed_limit = |q: &Proven| {
                q.arm == Some((d.test, d.no))
                    && q.domain.witness == MarkWitness::Edge(d.test, d.no)
                    && matches!(q.fact(), Fact::DirectLimit {
                        holder, limit: ReferenceLimitKind::Branch, ..
                    } if *holder == name)
            };
            if yes == no || !out.iter().any(failed_limit) {
                continue;
            }
            if let Some(start) = d.acquisition {
                // The fork is before the guard view. Its failure edge
                // cannot describe that point. An already proved terminal
                // dot exists exclusively on the failing continuation.
                // Keep the original Operand, witness and order, moving
                // only the physical home of this clause.
                let (Some(acquire), Some(failed), Some(passed)) =
                    (nodes.get(p.node()), nodes.get(no), nodes.get(yes))
                else {
                    continue;
                };
                let row = |n: &roxmltree::Node<'_, '_>| {
                    n.attribute("data-rv-line")?.parse::<usize>().ok()
                };
                if row(failed) != row(passed)
                    || !row(failed).is_some_and(|r| r > d.line)
                    || row(acquire) != Some(start)
                    || start >= d.line
                    || ![failed, passed]
                        .iter()
                        .all(|n| n.attribute("data-rv-event") == Some("ref_go_out_of_scope"))
                {
                    continue;
                }
                // Before layout this operand is a reserved slot. It has
                // a compiler body and a row, but no SVG node or column.
                let Some(k) = single(out.iter().enumerate().filter_map(|(k, q)| {
                    (failed_limit(q)
                        && matches!(q.fact(), Fact::DirectLimit { exposed: false, .. })
                        && q.domain.body == p.domain.body
                        && q.domain.view == View::Borrowck
                        && q.domain.mark == MarkRef::Operand(d.test)
                        && extra.source_line(q.node(), p.domain.body.def_index()) == Some(start)
                        && q.cue().is_none()
                        && q.execution.guard_exits.is_none()
                        && q.execution.phrase.is_none()
                        && q.execution.early_exits.is_empty())
                    .then_some(k)
                })) else {
                    continue;
                };
                if !failures.iter().all(|&j| out[k].order < out[j].order) {
                    continue;
                }
                transfers.push((k, no));
                edits.push((k, d));
                continue;
            }
            let mut shoulder = Vec::new();
            for (i, q) in out.iter().enumerate() {
                let Fact::Caption {
                    label:
                        captions::Label::Arm {
                            hash: h,
                            branch,
                            index: 1,
                            subject,
                            name: n,
                            gray: false,
                            ..
                        },
                } = q.fact()
                else {
                    continue;
                };
                if *branch != d.branch || *h != hash || subject != &name.id || *n != name.name {
                    continue;
                }
                let Some(node) = nodes.get(q.node()) else {
                    continue;
                };
                if node.attribute("data-rv-incoming") == Some("true")
                    && node.attribute("data-rv-rule") == Some("fork_cell")
                    && node.attribute("data-rv-line").and_then(|s| s.parse().ok()) == Some(d.line)
                    && !node.has_attribute("data-rv-line-end")
                    && q.cue().is_none()
                {
                    shoulder.push(i);
                }
            }
            if shoulder.is_empty() {
                continue;
            }
            shoulder.extend(failures);
            edits.extend(shoulder.into_iter().map(|i| (i, d)));
        }
        for (i, d) in pending {
            out[i].execution.possible_guard_limit = Some(Box::new(d));
        }
        for (i, target) in transfers {
            out[i].node = target;
        }
        for (i, d) in edits {
            out[i].execution.guard_departure = Some(Box::new(d));
            out[i].evidence.push_str(&format!(
                "; guard {:?} -> {:?} retires the binding at {:?} before {:?}",
                d.test, d.no, d.failure, d.fallback
            ));
        }
    }
}

/// A single lexical brace can collect both retirements. It would be wrong
/// to label that common scope end as a failed guard. Keep the qualified
/// direct-use limit on the dot that actually acquires and freezes the slot.
pub(super) fn shared_limits(out: &mut [Proven], nodes: &[roxmltree::Node<'_, '_>]) {
    for i in 0..out.len() {
        let Some(mut d) = out[i].execution.possible_guard_limit.take() else {
            continue;
        };
        let p = &out[i];
        if p.execution.guard_departure.is_some()
            || p.cue().is_some()
            || p.execution.guard_exits.is_some()
            || p.execution.phrase.is_some()
            || !p.execution.early_exits.is_empty()
        {
            continue;
        }
        let Some(start) = d.acquisition else { continue };
        let Some(n) = nodes.get(p.node()) else {
            continue;
        };
        let row =
            |node: &roxmltree::Node<'_, '_>| node.attribute("data-rv-line")?.parse::<usize>().ok();
        if row(n) != Some(start) || start >= d.line || n.attribute("data-rv-kind") != Some("dot") {
            continue;
        }
        let Fact::DirectLimit { holder, .. } = p.fact() else {
            continue;
        };
        let here = |q: &Proven| q.domain.body == p.domain.body && q.node() == p.node();
        if !out.iter().any(|q|here(q) && q.domain.witness==MarkWitness::Point(Cut::At(d.view))
              && matches!(q.fact(),Fact::Borrow{loan,usage:Some(BorrowUse::Guard{..}),..} if loan.source==*holder))
           || !out.iter().any(|q|here(q) && matches!(q.fact(),Fact::Store{dest,..} if dest==holder)) {
            continue
        }
        let Some(end)=single(out.iter().filter_map(|q|{
            if q.domain.body!=p.domain.body || q.node()==p.node() || q.arm.is_some()
                || !matches!(q.fact(),Fact::StorageEnd{place,initialized:Some(true),parameter:false} if place==holder) {return None}
            let MarkWitness::Union(witnesses)=&q.domain.witness else {return None};
            if witnesses.len()!=2 || ![d.success,d.failure].iter().all(|&x|
                 witnesses.contains(&MarkWitness::Point(Cut::At(x)))) {return None}
            let finish=nodes.get(q.node())?;
            if finish.attribute("data-rv-event")!=Some("ref_go_out_of_scope")
                || finish.attribute("data-hash")?!=n.attribute("data-hash")? {return None}
            row(finish).filter(|&x|x>d.line)
        })) else {continue};
        d.shared_end = Some(end);
        out[i].evidence.push_str(&format!(
            "; guard {:?} fails on {:?} before the shared scope end at {:?} or {:?}",
            d.test, d.no, d.failure, d.success
        ));
        out[i].execution.guard_departure = Some(d);
    }
}
