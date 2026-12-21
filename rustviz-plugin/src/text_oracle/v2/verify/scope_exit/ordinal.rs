//! Narrate ordered evaluation of a repeated Option<bool> operand.
//! Preserve every written copy, handoff and early return. The only
//! elided Copy is rustc's hidden boolean feeding its own switch (C8b).
use super::condition::{occurrence, Occurrence};
use super::*;
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    LangItem,
};
use rustc_span::Span;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in super::super::super) struct Step {
    pub operation: Occurrence,
    #[serde(serialize_with = "location")]
    pub split: Location,
    #[serde(serialize_with = "location")]
    pub yes: Location,
    #[serde(serialize_with = "location")]
    pub no: Location,
    #[serde(serialize_with = "location")]
    pub write: Location,
    #[serde(serialize_with = "location")]
    pub exit: Location,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in super::super::super) struct Part {
    pub steps: Vec<Step>,
    pub index: usize,
    pub together: bool,
}

struct Chains(Vec<Vec<Span>>);
impl<'tcx> Visitor<'tcx> for Chains {
    fn visit_expr(&mut self, e: &hir::Expr<'tcx>) {
        // Exclude calls from neighboring statements and from the
        // body. All operands must be the consecutive tests of this let.
        fn chain(e: &hir::Expr<'_>, parts: &mut Vec<Span>) -> bool {
            use hir::ExprKind::*;
            match e.kind {
                DropTemps(x) => chain(x, parts),
                Let(..) => true,
                Binary(op, l, r)
                    if op.node == hir::BinOpKind::And
                        && chain(l, parts)
                        && matches!(r.kind, Match(_, _, hir::MatchSource::TryDesugar(_))) =>
                {
                    parts.push(r.span.source_callsite());
                    true
                }
                _ => false,
            }
        }
        if let hir::ExprKind::If(cond, _, _) = e.kind {
            let mut v = Vec::new();
            if chain(cond, &mut v) && (2..=3).contains(&v.len()) {
                self.0.push(v)
            }
        }
        intravisit::walk_expr(self, e);
    }
}

fn unique<T>(mut candidates: impl Iterator<Item = T>) -> Option<T> {
    let a = candidates.next()?;
    candidates.next().is_none().then_some(a)
}

fn private_bool(mir: &Body<'_>, a: &Occurrence) -> Option<(Location, Location, Location)> {
    use rustc_middle::mir::visit::{PlaceContext, Visitor as MirVisitor};
    struct Uses(Local, Vec<Location>);
    impl<'tcx> MirVisitor<'tcx> for Uses {
        fn visit_local(&mut self, l: Local, cx: PlaceContext, at: Location) {
            if l == self.0 && cx.is_use() {
                self.1.push(at)
            }
        }
    }
    let StatementKind::Assign(pair) = &mir[a.read.block].statements[a.read.statement_index].kind
    else {
        return None;
    };
    let dest = pair.0.as_local()?;
    let split = mir.terminator_loc(a.read.block);
    let TerminatorKind::SwitchInt { discr, targets } = &mir[a.read.block].terminator().kind else {
        return None;
    };
    let yes = targets.target_for_value(1).start_location();
    let no = targets.target_for_value(0).start_location();
    if discr.place()?.as_local() != Some(dest)
        || yes == no
        || targets.all_targets().len() != 2
        || !mir.local_decls[dest].ty.is_bool()
        || matches!(mir.local_decls[dest].local_info(), LocalInfo::User(_))
        // The branch is the desugaring. rustc attributes the assignment
        // of its Continue payload to the written operand itself.
        || !mir.source_info(a.result).span.source_callsite()
            .source_equal(mir.source_info(a.call).span.source_callsite())
    {
        return None;
    }
    // Exactly one write and one use, including cleanup and alternate
    // blocks. Neither the Continue payload nor the intervening slot
    // is the result of the function or another user's assignment.
    for (l, sites) in [
        (Local::from_u32(a.payload), [a.result, a.read]),
        (dest, [a.read, split]),
    ] {
        if l == RETURN_PLACE || mir.args_iter().any(|arg| arg == l) {
            return None;
        }
        let mut visitor = Uses(l, Vec::new());
        visitor.visit_body(mir);
        if visitor.1 != sites {
            return None;
        }
    }
    Some((split, yes, no))
}

struct Group {
    keep: Vec<usize>,
    omit: Vec<usize>,
    steps: Vec<Step>,
    together: bool,
}
fn checked<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    proofs: &[Proven],
    node: usize,
    ids: &[usize],
) -> Option<Group> {
    let valid = |p: &Proven| {
        p.execution.phrase.is_none()
            && p.capture.is_none()
            && p.expansion.is_none()
            && p.approach.is_none()
            && p.departure.is_none()
            && p.execution.completion.is_none()
            && p.execution.poll.is_none()
            && p.execution.jump.is_none()
            && p.execution.drop_regions.is_empty()
            && p.contrast.is_none()
            && p.both.is_none()
    };
    let hands = ids
        .iter()
        .copied()
        .filter(|&i| matches!(proofs[i].fact(), Fact::Handoff { .. }))
        .collect::<Vec<_>>();
    let count = hands.len();
    if !(2..=3).contains(&count)
        || ![count * 3, count * 4].contains(&ids.len())
        || !ids.iter().all(|&i| valid(&proofs[i]))
    {
        return None;
    }
    let together = ids.len() == count * 4;
    let first = &proofs[hands[0]];
    if !matches!(first.cue(),Some(Cue::Enum{choice:Choice::Variant(name),selected,..})
        if name=="Some" && tcx.is_lang_item(*selected,LangItem::OptionSome))
    {
        return None;
    }
    let Fact::Handoff { delivery } = first.fact() else {
        return None;
    };
    let ItemOrigin::Binding {
        place,
        mode: Pass::Copy,
    } = &delivery.origin
    else {
        return None;
    };
    let name = format!("{}?", place.name);
    if name.len() > 42
        || !place.name.chars().all(|c| c.is_alphanumeric() || c == '_')
        || !place.id.projection.is_empty()
    {
        return None;
    }
    let body = &first.domain.body;
    if !ids.iter().all(|&i| &proofs[i].domain.body == body) {
        return None;
    }
    let mut chains = Chains(Vec::new());
    chains.visit_body(tcx.hir_maybe_body_owned_by(mir.source.def_id().as_local()?)?);
    let first_span = mir.source_info(delivery.read).span.source_callsite();
    let spans = unique(
        chains
            .0
            .into_iter()
            .filter(|v| v.len() == count && v[0].source_equal(first_span)),
    )?;
    let dom = mir.basic_blocks.dominators();
    let mut steps: Vec<Step> = Vec::new();
    let mut keep = vec![];
    let mut omit = vec![];
    let mut results = vec![];
    let point = |x| MarkWitness::Point(Cut::At(x));
    for (index, span) in spans.iter().copied().enumerate() {
        if span.from_expansion()
            || span.is_dummy()
            || (index > 0 && spans[index - 1].hi() >= span.lo())
        {
            return None;
        }
        let operation = occurrence(tcx, mir, span, &name)?;
        let (split, yes, no) = private_bool(mir, &operation)?;
        let op = &operation;
        let hand = &proofs[hands[index]];
        let Fact::Handoff { delivery: d } = hand.fact() else {
            return None;
        };
        if op.operand != place.id.local.as_u32()
            || hand.domain.witness != point(op.call)
            || d.read != op.call
            || d.definitions != [op.copy]
            || d.mode != Pass::ByValue
            || d.source_side
            || d.receipt
            || d.parcel.is_some()
            || d.reborrow.is_some()
            || !matches!(&d.origin,ItemOrigin::Binding{place:p,mode:Pass::Copy} if p==place)
            || !matches!(&d.destination,Recipient::Argument{callee,slot:0} if callee=="the ? operator")
            || !d
                .input
                .as_ref()
                .is_some_and(|src| src.local.as_u32() == op.input && src.projection.is_empty())
        {
            return None;
        }
        if let Some(prev) = steps.last() {
            if hand.arm() != Some((prev.split, prev.yes))
                || !recheck::must_visit(mir, prev.yes.block, op.call.block)
                || !dom.dominates(prev.yes.block, op.call.block)
                || prev.operation.flow == op.flow
            {
                return None;
            }
        }
        let copied=unique(proofs.iter().enumerate().filter_map(|(n,p)|
            (valid(p) && &p.domain.body==body && p.domain.witness==point(op.copy)
              && p.arm()==hand.arm() && p.cue()==hand.cue()
              && matches!(p.fact(),Fact::Copy{source,operand:0,to:Destination::Unspecified} if source==place)).then_some(n)))?;
        if (proofs[copied].node == node) != together {
            return None;
        }
        if together {
            keep.push(copied)
        }
        keep.push(hands[index]);
        let success = unique(ids.iter().copied().filter(|&n| {
            let p = &proofs[n];
            p.domain.witness == point(op.read)
                && p.arm() == Some((op.test, op.success))
                && matches!(p.fact(),Fact::Copy{source,operand:0,to:Destination::Unspecified}
                    if source.id.local.as_u32()==op.payload && source.id.projection.is_empty())
        }))?;
        omit.push(success);
        let result = unique(ids.iter().copied().filter(|&n| {
            let p = &proofs[n];
            matches!(p.fact(),Fact::Result{dest,via:ResultPath::EarlyReturn{
                branch,input,family:"Option",residual,moves_parse_error:false},..}
                if *branch==op.call && dest.id.local==RETURN_PLACE && dest.id.projection.is_empty()
                && input.local.as_u32()==op.input && input.projection.is_empty()
                && residual.local.as_u32()==op.flow)
        }))?;
        let p = &proofs[result];
        let MarkWitness::Edge(write, back) = p.domain.witness else {
            return None;
        };
        let (test, exit) = p.arm()?;
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(target),
            ..
        } = &mir[write.block].terminator().kind
        else {
            return None;
        };
        if test != op.test
            || exit == op.success
            || exit != exit.block.start_location()
            || write != mir.terminator_loc(write.block)
            || target.start_location() != back
            || !tcx.is_lang_item(func.const_fn_def()?.0, LangItem::TryTraitFromResidual)
            || !span.source_equal(mir.source_info(write).span.source_callsite())
            || !recheck::must_visit(mir, exit.block, write.block)
            || destination.as_local() != Some(RETURN_PLACE)
        {
            return None;
        }
        results.push(result);
        steps.push(Step {
            operation,
            split,
            yes,
            no,
            write,
            exit,
        });
    }
    keep.extend(results);
    if keep.len() + omit.len() != ids.len()
        || omit.len() != count
        || keep.iter().chain(&omit).copied().collect::<BTreeSet<_>>()
            != ids.iter().copied().collect::<BTreeSet<_>>()
    {
        return None;
    }
    Some(Group {
        keep,
        omit,
        steps,
        together,
    })
}

pub(super) fn arrange(
    tcx: TyCtxt<'_>,
    owners: &BTreeMap<u32, hir::def_id::LocalDefId>,
    printed: &mut Vec<Proven>,
    first: usize,
) {
    let mut groups = BTreeMap::<usize, Vec<usize>>::new();
    for (i, p) in printed.iter().enumerate().skip(first) {
        groups.entry(p.node).or_default().push(i);
    }
    let mut omit = BTreeSet::new();
    for (node, ids) in groups {
        if ![6,8,9,12].contains(&ids.len()) || ids.iter().filter(|&&i|matches!(printed[i].fact(),
            Fact::Handoff{delivery} if matches!(&delivery.destination,Recipient::Argument{callee,slot:0} if callee=="the ? operator"))).count()<2 {continue}
        let Some(&id) = owners.get(&printed[ids[0]].domain.body.def_index()) else {
            continue;
        };
        let mir = &crate::portable::get_body_with_borrowck_facts(tcx, id).body;
        let Some(group) = checked(tcx, mir, printed, node, &ids) else {
            continue;
        };
        // The input proof list can group records by kind. Arrange
        // this one node in source order before assigning its ranges.
        let mut current = ids
            .iter()
            .copied()
            .filter(|n| !group.omit.contains(n))
            .collect::<Vec<_>>();
        let slots = current.clone();
        for (index, source) in group.keep.into_iter().enumerate() {
            let i = slots[index];
            let at = current.iter().position(|&n| n == source).unwrap();
            printed.swap(i, slots[at]);
            current.swap(index, at);
            printed[i].execution.phrase = Some(templates::Phrase::RepeatedInput(Box::new(Part {
                steps: group.steps.clone(),
                index,
                together: group.together,
            })));
        }
        omit.extend(group.omit);
    }
    if !omit.is_empty() {
        let mut i = 0;
        printed.retain(|_| {
            let keep = !omit.contains(&i);
            i += 1;
            keep
        });
    }
}
