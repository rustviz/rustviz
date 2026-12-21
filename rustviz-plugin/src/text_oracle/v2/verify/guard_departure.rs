//! The incoming edge of the fallback arm can still carry events for a
//! reference belonging to the first pattern. Prove its retirement before
//! entering the fallback. The arm name alone cannot place the binding.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{self as hir, ExprKind};

#[derive(Clone, Copy, Serialize)]
pub(in super::super) struct Departure {
    pub(in super::super) line: usize,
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
            || self.tcx.row_of(guard.span) != self.tcx.end_row_of(guard.span)
        {
            return None;
        }
        let line = rows.get(&self.tcx.row_of(guard.span).0)?.0;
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
                branch: which.branch.local_id.as_u32(),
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
        rows: &marks::Rows,
    ) {
        let mut edits = Vec::new();
        for p in out.iter() {
            let Some((name, d)) = self.departing_guard(p, rows) else {
                continue;
            };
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
            if yes == no || !out.iter().any(|q|q.arm == Some((d.test,d.no))
                && q.domain.witness == MarkWitness::Edge(d.test,d.no)
                && matches!(q.fact(),Fact::DirectLimit {holder,limit:ReferenceLimitKind::Branch,..} if *holder == name)) {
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
        for (i, d) in edits {
            out[i].execution.guard_departure = Some(Box::new(d));
            out[i].evidence.push_str(&format!(
                "; guard {:?} -> {:?} retires the binding at {:?} before {:?}",
                d.test, d.no, d.failure, d.fallback
            ));
        }
    }
}
