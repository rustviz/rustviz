//! A question mark in a macro expansion need not have a visible
//! question mark at its call site. Name the invocation only if it
//! denotes this exact operation, with a single copied operand.
use super::*;
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
};
use rustc_span::{
    hygiene::{ExpnKind, MacroKind},
    Span,
};

#[derive(PartialEq, Eq, Debug, Clone, Serialize)]
pub(in super::super::super) struct Invocation {
    pub written: String,
    pub line: usize,
    #[serde(serialize_with = "location")]
    pub copy: Location,
    #[serde(serialize_with = "location")]
    pub call: Location,
    #[serde(serialize_with = "location")]
    pub write: Location,
    #[serde(serialize_with = "location")]
    pub failure: Location,
}

struct Condition {
    invocation: Span,
    binding: Span,
    questions: Vec<hir::HirId>,
    matching: Vec<hir::HirId>,
}
impl<'tcx> Visitor<'tcx> for Condition {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        use hir::ExprKind::*;
        match e.kind {
            Match(_, _, hir::MatchSource::TryDesugar(_)) => self.questions.push(e.hir_id),
            If(test, _, _) => {
                let test = match test.kind {
                    DropTemps(inner) => inner,
                    _ => test,
                };
                if let Binary(op, first, right) = test.kind {
                    if let Let(bound) = first.kind {
                        if op.node == hir::BinOpKind::And
                            && bound.pat.span.contains(self.binding)
                            && !bound.pat.span.from_expansion()
                            && right.span.source_callsite().source_equal(self.invocation)
                        {
                            self.matching.push(right.hir_id);
                        }
                    }
                }
            }
            _ => {}
        }
        intravisit::walk_expr(self, e);
    }
}

// Require a single user invocation. A nested invocation or a macro
// duplicating its argument is not identified by the outer span.
fn invocation(span: Span) -> Option<(Span, String)> {
    let mut calls = span
        .macro_backtrace()
        .filter(|x| matches!(x.kind, ExpnKind::Macro(..)));
    let outer = calls.next()?;
    let ExpnKind::Macro(MacroKind::Bang, sym) = outer.kind else {
        return None;
    };
    let call = outer.call_site;
    if calls.next().is_some()
        || call.is_dummy()
        || call.from_expansion()
        || !call.source_equal(span.source_callsite())
        || outer.macro_def_id.is_none()
    {
        return None;
    }
    Some((call, sym.as_str().to_owned()))
}

fn only(mut iter: impl Iterator<Item = usize>) -> Option<usize> {
    let first = iter.next()?;
    iter.next().is_none().then_some(first)
}

pub(super) fn labels<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    ends: &Ends<'_>,
    early: &Proven,
    proofs: &[Proven],
    call: Location,
    write: Location,
    failure: Location,
) -> Option<(templates::Phrase, Vec<(usize, templates::Phrase)>)> {
    let &[(line, true, at)] = early.execution.early_exits.as_slice() else {
        return None;
    };
    if at != write || !ends.resource || !ends.place.id.projection.is_empty() {
        return None;
    }
    let (span, mac) = invocation(mir.source_info(call).span)?;
    if invocation(mir.source_info(write).span)? != (span, mac.clone())
        || !mir
            .source_info(call)
            .span
            .source_equal(mir.source_info(write).span)
    {
        return None;
    }
    let binding = mir.local_decls[ends.place.id.local].source_info.span;
    let mut condition = Condition {
        invocation: span,
        binding,
        questions: vec![],
        matching: vec![],
    };
    condition.visit_body(tcx.hir_maybe_body_owned_by(mir.source.def_id().as_local()?)?);
    if condition.questions.len() != 1 || condition.matching != condition.questions {
        return None;
    }
    let Cue::All(steps) = early.cue()? else {
        return None;
    };
    let [(from, to, first), (_, _, _)] = steps.as_slice() else {
        return None;
    };
    let Cue::Enum {
        choice: Choice::Variant(variant),
        source,
        ..
    } = first
    else {
        return None;
    };
    if variant != "Some"
        || !source.projection.is_empty()
        || !mir.args_iter().any(|a| a == source.local)
    {
        return None;
    }

    // This is a checked Try::branch call (proved by the caller). Require
    // the single compiler copy of a named operand just before that call.
    let TerminatorKind::Call { args, .. } = &mir[call.block].terminator().kind else {
        return None;
    };
    let [arg] = args.as_ref() else { return None };
    let Operand::Move(input) = &arg.node else {
        return None;
    };
    let copy = Location {
        block: call.block,
        statement_index: call.statement_index.checked_sub(1)?,
    };
    let StatementKind::Assign(pair) = &mir[copy.block].statements[copy.statement_index].kind else {
        return None;
    };
    let (slot, Rvalue::Use(Operand::Copy(src))) = pair.as_ref() else {
        return None;
    };
    if slot != input
        || slot.as_local().is_none()
        || src.as_local().is_none()
        || !span.contains(mir.source_info(copy).span.source_callsite())
    {
        return None;
    }
    let operand = PlaceId::new(tcx, *src);
    let temp = PlaceId::new(tcx, *input);
    let point = |loc| MarkWitness::Point(Cut::At(loc));
    let clear = |q: &Proven| {
        q.domain.body == early.domain.body
            && q.execution.phrase.is_none()
            && q.capture.is_none()
            && q.expansion.is_none()
            && q.execution.poll.is_none()
            && q.execution.expanded_try.is_none()
            && q.contrast.is_none()
            && q.both.is_none()
            && q.approach.is_none()
            && q.departure.is_none()
            && q.execution.drop_regions.is_empty()
    };
    let hand=only(proofs.iter().enumerate().filter_map(|(i,q)| {
        if !clear(q) || q.domain.witness!=point(call) || q.cue()!=Some(first) {return None}
        let (a,b)=q.arm()?;
        (matches!(q.fact(),Fact::Handoff{delivery} if delivery.read==call
            && delivery.input.as_ref()==Some(&temp) && delivery.definitions==[copy]
            && delivery.mode==Pass::ByValue && !delivery.source_side && !delivery.receipt
            && delivery.parcel.is_none() && delivery.reborrow.is_none()
            && matches!(&delivery.destination,Recipient::Argument{callee,slot:0} if callee=="the ? operator")
            && matches!(&delivery.origin,ItemOrigin::Binding{place,mode:Pass::Copy} if place.id==operand))
            && *from==format!("{a:?}") && *to==format!("{b:?}")).then_some(i)
    }))?;
    let before = proofs[..hand]
        .iter()
        .rev()
        .find(|p| p.node == proofs[hand].node)?;
    let Fact::Copy { source: copied, .. } = before.fact() else {
        return None;
    };
    if !clear(before)
        || before.domain.witness != point(copy)
        || before.cue() != Some(first)
        || before.arm() != proofs[hand].arm()
        || copied.id != operand
    {
        return None;
    }
    let written = tcx.sess.source_map().span_to_snippet(span).ok()?;
    if written.len() > 42
        || !mac
            .chars()
            .chain(copied.name.chars())
            .all(|ch| ch.is_alphanumeric() || ch == '_')
        || written != format!("{mac}!({})", copied.name)
    {
        return None;
    }

    let same = |q: &Proven| clear(q) && q.arm() == early.arm() && q.cue() == early.cue();
    let exit = only(proofs.iter().enumerate().filter_map(|(i, q)| {
        (same(q)
            && q.domain.witness == point(failure)
            && q.node == early.node
            && matches!(q.fact(),Fact::Drop{place,..} if place==ends.place))
        .then_some(i)
    }))?;
    let empty=only(proofs.iter().enumerate().filter_map(|(i,q)|
        (same(q) && q.execution.early_exits==early.execution.early_exits && q.execution.moved_string
            && matches!(q.fact(),Fact::NoPayload{subject,place,checked:true,known:None,variant:None,boxed:false,..}
                if subject==source && place.id==*source)).then_some(i)))?;
    let TerminatorKind::Call {
        target: Some(back), ..
    } = &mir[write.block].terminator().kind
    else {
        return None;
    };
    let result = only(proofs.iter().enumerate().filter_map(|(i, q)| {
        (same(q)
            && q.domain.witness == MarkWitness::Edge(write, back.start_location())
            && matches!(q.fact(),Fact::Result{dest,via:ResultPath::Whole,..}
               if dest.id.local==RETURN_PLACE && dest.id.projection.is_empty()))
        .then_some(i)
    }))?;
    let proof = Box::new(Invocation {
        written,
        line,
        copy,
        call,
        write,
        failure,
    });
    let labels = [exit, empty, result, hand]
        .into_iter()
        .map(|index| (index, templates::Phrase::InInvocation(proof.clone())))
        .collect();
    Some((templates::Phrase::AfterInvocation(proof), labels))
}
