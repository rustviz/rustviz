//! A drop flag can guard a replacement or an early exit on a line
//! with more than one `?`. Name the operation that selected this arm.
//! The line is a display hint only. The flag still needs its own proof.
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

fn operand(c: &Compiler<'_, '_>, p: &Proven, questions: &mut Option<Questions>) -> Option<Cue> {
    let prior @ Cue::Enum { choice, source, .. } = p.cue.as_ref()? else {
        return None;
    };
    let Fact::Drop {
        decision,
        flag,
        temporary: false,
        place,
        exit,
        leg,
        ..
    } = p.fact()
    else {
        return None;
    };
    match decision {
        DropDecision::Direct if *flag => {}
        DropDecision::ConditionalFields { field_flag }
            if !*flag
                && exit.is_some()
                && matches!(choice, Choice::Residual)
                && place.id.projection.is_empty()
                && field_flag.local == place.id.local
                && !field_flag.projection.is_empty() => {}
        _ => return None,
    }
    let MarkWitness::Point(Cut::At(site)) = p.domain.witness else {
        return None;
    };
    let TerminatorKind::Drop {
        place: root,
        replace,
        ..
    } = c.term(site)?
    else {
        return None;
    };
    if c.mir[site.block].is_cleanup || root.as_local() != Some(place.id.local) {
        return None;
    }
    // A flag can belong to a member of the dropped product. An
    // earlier residual may skip that member, then a store before
    // another residual may leave it live. Identify the residual of
    // this proof even when the two drops share the same terminator.
    if !place.id.projection.is_empty() {
        let field = state::State::product_place(c, &place.id)?;
        if *replace
            || exit.is_none()
            || !matches!(choice, Choice::Residual)
            || field
                .projection
                .iter()
                .any(|e| !matches!(e, ProjectionElem::Field(..)))
            || PlaceId::new(c.tcx, field) != place.id
            || !field
                .ty(c.mir, c.tcx)
                .ty
                .needs_drop(c.tcx, c.mir.typing_env(c.tcx))
        {
            return None;
        }
    }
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
    if span.is_dummy() || span.from_expansion() {
        return None;
    }
    let success = match (choice, replace, *exit) {
        (Choice::Continue, true, None) if at == site => true,
        (Choice::Residual, false, Some(exit)) => {
            let location = |(bb, i): (u32, u32)| Location {
                block: BasicBlock::from_u32(bb),
                statement_index: i as usize,
            };
            let from = location(exit);
            if !span.source_equal(written_at(from, hir::LangItem::TryTraitFromResidual)?) {
                return None;
            }
            c.destruction_route(Some(from), leg.map(location), site)?;
            false
        }
        _ => return None,
    };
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
        success,
        prior: Some(Box::new(prior.clone())),
    })
}

pub(in super::super) fn name_operands(c: &Compiler<'_, '_>, proofs: &mut [Proven]) {
    let mut questions = None;
    for p in proofs {
        if p.capture.is_some()
            || p.expansion.is_some()
            || p.contrast.is_some()
            || p.both.is_some()
            || p.execution.poll.is_some()
        {
            continue;
        }
        if let Some(label) = operand(c, p, &mut questions) {
            // check_conditions independently replays the prior cue, HIR
            // expression, discriminant, selected edge and its reachability.
            p.cue = Some(label);
        }
    }
}
