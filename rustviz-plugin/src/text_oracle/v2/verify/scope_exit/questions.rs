//! If only one residual on a crowded line is proved to drop this value,
//! identify the operation by the HIR expression and both MIR calls.
//! The line only tells us when the generic question mark is ambiguous.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
};
use rustc_span::{DesugaringKind, Span};

#[derive(Default)]
struct Questions(Vec<(u32, Span)>);

impl<'tcx> Visitor<'tcx> for Questions {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if matches!(
            e.kind,
            hir::ExprKind::Match(_, _, hir::MatchSource::TryDesugar(_))
        ) {
            self.0
                .push((e.hir_id.local_id.as_u32(), e.span.source_callsite()));
        }
        intravisit::walk_expr(self, e);
    }
}

fn operand(
    c: &Compiler<'_, '_>,
    p: &Proven,
    exit: Location,
    questions: &mut Option<Questions>,
) -> Option<Cue> {
    let prior @ Cue::Enum {
        choice: Choice::Residual,
        source,
        ..
    } = p.cue.as_ref()?
    else {
        return None;
    };
    let arm = p.arm()?;
    let at = c.selected_operation(p, arm)?;
    if !source.projection.is_empty() || !c.forces_test(arm.1.block, at.block) {
        return None;
    }
    let &[call] = c.definitions.get(&source.local)?.as_slice() else {
        return None;
    };
    let written_at = |site: Location, item| {
        let span = c.mir.source_info(site).span;
        let TerminatorKind::Call {
            func,
            target: Some(_),
            ..
        } = c.term(site)?
        else {
            return None;
        };
        (span.is_desugaring(DesugaringKind::QuestionMark)
            && c.tcx.is_lang_item(func.const_fn_def()?.0, item))
        .then(|| span.source_callsite())
    };
    let span = written_at(call, hir::LangItem::TryTraitBranch)?;
    if span.is_dummy()
        || span.from_expansion()
        || !span.source_equal(written_at(exit, hir::LangItem::TryTraitFromResidual)?)
    {
        return None;
    }
    if questions.is_none() {
        let mut sites = Questions::default();
        sites.visit_body(
            c.tcx
                .hir_maybe_body_owned_by(c.mir.source.def_id().as_local()?)?,
        );
        *questions = Some(sites);
    }
    let sites = &questions.as_ref()?.0;
    let mut matching = sites.iter().filter(|(_, s)| span.source_equal(*s));
    let &(expression, _) = matching.next()?;
    if matching.next().is_some()
        || !sites
            .iter()
            .any(|&(i, s)| i != expression && c.tcx.row_of(s) == c.tcx.row_of(span))
    {
        return None;
    }
    let source_map = c.tcx.sess.source_map();
    let written = source_map.span_to_snippet(span).ok()?;
    // Keep one short, unique source spelling. Never select a name by
    // its position among equally spelled operands.
    if written.len() > 42
        || !written.ends_with('?')
        || !written
            .chars()
            .all(|ch| ch.is_alphanumeric() || "_?*.():".contains(ch))
        || sites.iter().any(|&(i, s)| {
            i != expression && source_map.span_to_snippet(s).ok().as_ref() == Some(&written)
        })
    {
        return None;
    }
    Some(Cue::Question {
        expression,
        call,
        written,
        line: None,
        success: false,
        prior: Some(Box::new(prior.clone())),
    })
}

pub(in super::super) fn name_operands<'tcx>(
    c: &Compiler<'_, 'tcx>,
    state: &mut state::State<'_, 'tcx>,
    proofs: &mut [Proven],
) {
    let mut questions = None;
    for p in proofs {
        let Fact::Drop {
            decision: DropDecision::Direct,
            flag: true,
            temporary: false,
            exit: Some((bb, i)),
            place,
            ..
        } = p.fact()
        else {
            continue;
        };
        if !place.id.projection.is_empty()
            || p.capture.is_some()
            || p.expansion.is_some()
            || p.contrast.is_some()
            || p.both.is_some()
            || p.execution.poll.is_some()
            || !matches!(
                p.cue,
                Some(Cue::Enum {
                    choice: Choice::Residual,
                    ..
                })
            )
        {
            continue;
        }
        let at = Location {
            block: BasicBlock::from_u32(*bb),
            statement_index: *i as usize,
        };
        let Some(label) = operand(c, p, at, &mut questions) else {
            continue;
        };
        if state.definite_drop(c, p, &mut false) != Some(true) {
            continue;
        }
        // Recheck both the prior cue and this label in check_conditions.
        p.cue = Some(label);
    }
}
