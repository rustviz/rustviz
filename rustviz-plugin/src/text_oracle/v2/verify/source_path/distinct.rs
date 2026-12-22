//! Resolve two sources of ambiguity at a fork. A method can be
//! called again, and two alternatives can lead into a single arm.
use super::*;
use crate::row_space::RowOf;

fn test_id(expr: &hir::Expr<'_>) -> u32 {
    let test = match expr.kind {
        ExprKind::DropTemps(inner) => inner,
        _ => expr,
    };
    test.hir_id.local_id.as_u32()
}

impl Compiler<'_, '_> {
    fn retested(&self, p: &Proven, index: &Matches<'_>) -> Option<BranchDescription> {
        let Cue::All(parts) = p.cue()? else {
            return None;
        };
        let [(
            _,
            _,
            Cue::CallTest {
                call: a,
                value: false,
                written: x,
                expression: i,
            },
        ), (
            _,
            _,
            Cue::CallTest {
                call: b,
                value: true,
                written: y,
                expression: j,
            },
        ), tail @ ..] = parts.as_slice()
        else {
            return None;
        };
        if x != y || a == b || i == j {
            return None;
        }
        let select = p.arm()?;
        let at = self.selected_operation(p, select)?;
        let line = |loc: Location| {
            self.rows
                .get(&self.tcx.row_of(self.mir.source_info(loc).span).0)
                .map(|r| r.0)
        };
        let (first, next) = (line(*a)?, line(*b)?);
        if first >= next {
            return None;
        }
        for e in &index.conditionals {
            let ExprKind::If(outer, _, Some(inner)) = e.kind else {
                continue;
            };
            let ExprKind::If(second, yes, _) = inner.kind else {
                continue;
            };
            if test_id(outer) != *i || test_id(second) != *j {
                continue;
            }
            // A loan can end on the true edge itself, even when the
            // body is empty. Check the edge, not the span of its target,
            // which can be shared with the fallthrough.
            if tail.is_empty()
                && self.tested_outcomes(*b).is_some_and(|result|
                    select == (result.split, result.yes))
                && (matches!(p.domain().witness, MarkWitness::Edge(s,t) if (s,t)==select)
                    || yes.span.contains(self.mir.source_info(at).span))
            {
                return Some(BranchDescription::ElseIf {
                    first,
                    next,
                    written: x.clone(),
                });
            }
            let [(_, _, Cue::Enum { source, choice: Choice::Variant(variant), .. })] = tail else {
                return None;
            };
            let place = self.named(Place::from(source.local))?;
            if source.projection.is_empty()
                && place.id == *source
                && yes.span.contains(self.mir.source_info(select.0).span)
                && yes.span.contains(self.mir.source_info(at).span)
            {
                return Some(BranchDescription::Retest {
                    first,
                    next,
                    written: x.clone(),
                    subject: place.name,
                    variant: variant.clone(),
                    compact: false,
                });
            }
        }
        None
    }

    // In the borrow checker the accepted pattern can end in a
    // FalseEdge. Only real edges count. Require the two true
    // comparisons to be the complete set of ways into that block,
    // and the second failure to enter the other arm.
    fn matched_release(&self, p: &Proven, index: &Matches<'_>) -> Option<BranchDescription> {
        if p.arm().is_some()
            || p.cue().is_some()
            || p.both.is_some()
            || p.contrast.is_some()
            || p.execution.literal_tests.is_some()
            || !matches!(p.fact(),Fact::End{loan,link:None,guard_end:None,secondary:None,possible:None,..} if loan.index.is_some())
        {
            return None;
        }
        let MarkWitness::Edge(at, to) = p.domain().witness else {
            return None;
        };
        let TerminatorKind::FalseEdge {
            real_target,
            imaginary_target,
        } = self.term(at)?
        else {
            return None;
        };
        if real_target.start_location() != to || !self.real_edge(at, to) {
            return None;
        }
        let span = |loc| self.mir.source_info(loc).span;
        let &[x, y] = self.prev.get(&at)?.as_slice() else {
            return None;
        };
        let outcome = |split: Location| {
            let &[call] = self.prev.get(&split)?.as_slice() else {
                return None;
            };
            let test = self.tested_outcomes(call)?;
            (test.split == split && test.yes == at && span(call).source_equal(span(split)))
                .then_some(test)
        };
        let (mut left, mut right) = (outcome(x)?, outcome(y)?);
        if span(x).lo() > span(y).lo() {
            std::mem::swap(&mut left, &mut right)
        }
        let &[retry] = self.prev.get(&right.split)?.as_slice() else {
            return None;
        };
        if left.no != retry.block.start_location()
            || self.prev.get(&left.no)?.as_slice() != [left.split]
            || right.no != imaginary_target.start_location()
        {
            return None;
        }
        for m in &index.branches {
            let ExprKind::Match(_, [one, other], hir::MatchSource::Normal) = m.kind else {
                continue;
            };
            if one.guard.is_some()
                || other.guard.is_some()
                || !matches!(other.pat.kind, hir::PatKind::Wild)
                || !one.pat.span.source_equal(span(at))
                || one.pat.span.from_expansion()
                || !one.body.span.contains(span(to).source_callsite())
                || !other.body.span.contains(span(right.no).source_callsite())
            {
                continue;
            }
            let hir::PatKind::Or([a, b]) = one.pat.kind else {
                continue;
            };
            if !a.span.source_equal(span(left.split)) || !b.span.source_equal(span(right.split)) {
                continue;
            }
            let text = |pat: &hir::Pat<'_>| {
                let raw = self.tcx.sess.source_map().span_to_snippet(pat.span).ok()?;
                let name = raw.strip_prefix('"')?.strip_suffix('"')?;
                (raw.len() <= 14 && name.chars().all(|ch| ch.is_alphanumeric())).then_some(raw)
            };
            let (first, second) = (text(a)?, text(b)?);
            if first == second {
                return None;
            }
            return Some(BranchDescription::Matched {
                branch: m.hir_id.local_id.as_u32(),
                pattern: format!("{first} | {second}"),
                entries: vec![left.split, right.split, at, to],
            });
        }
        None
    }

    // Number only an unambiguous, non-nested pair of question
    // expressions. Their MIR ControlFlow results must be distinct,
    // the second evaluated only after the first Continue edge.
    fn questions_on_row(&self, p: &Proven, index: &Matches<'_>) -> Option<BranchDescription> {
        let Cue::All(parts) = p.cue()? else {
            return None;
        };
        let [(
            _,
            _,
            Cue::Enum {
                choice: Choice::Variant(variant),
                ..
            },
        ), tail @ ..] = parts.as_slice()
        else {
            return None;
        };
        if variant != "Some"
            || !(1..=2).contains(&tail.len())
            || p.both.is_some()
            || p.contrast.is_some()
        {
            return None;
        }
        let (
            _,
            _,
            Cue::Enum {
                choice: outcome,
                source,
                ..
            },
        ) = tail.last()?
        else {
            return None;
        };
        let success = match outcome {
            Choice::Continue => true,
            Choice::Residual => false,
            _ => return None,
        };
        let &[this] = self.definitions.get(&source.local)?.as_slice() else {
            return None;
        };
        let span = |q: Location| self.mir.source_info(q).span.source_callsite();
        let row = self.tcx.row_of(span(this));
        let mut sites = index
            .questions
            .iter()
            .map(|q| q.span.source_callsite())
            .filter(|s| self.tcx.row_of(*s) == row)
            .collect::<Vec<_>>();
        sites.sort_by_key(|s| s.lo());
        let &[first, next] = sites.as_slice() else {
            return None;
        };
        let second = tail.len() == 2;
        if first.hi() >= next.lo()
            || sites
                .iter()
                .any(|s| s.is_dummy() || s.from_expansion() || self.tcx.end_row_of(*s) != row)
            || !sites[usize::from(second)].source_equal(span(this))
        {
            return None;
        }
        let call = |s: rustc_span::Span| {
            let mut ops = self
                .mir
                .basic_blocks
                .indices()
                .map(|bb| self.mir.terminator_loc(bb))
                .filter(|at| {
                    s.source_equal(span(*at))
                        && matches!(self.term(*at), Some(TerminatorKind::Call { func, .. })
                            if func.const_fn_def().is_some_and(|(id,_)| self.tcx.is_lang_item(id, hir::LangItem::TryTraitBranch)))
                });
            let op = ops.next()?;
            ops.next().is_none().then_some(op)
        };
        let calls = vec![call(first)?, call(next)?];
        let TerminatorKind::Call {
            destination,
            target: Some(first_result),
            ..
        } = self.term(calls[0])?
        else {
            return None;
        };
        let first_split = self.mir.terminator_loc(*first_result);
        let (test, pass) = self.branch(calls[1])?;
        let Cue::Enum {
            choice: Choice::Continue,
            source: earlier,
            ..
        } = self.cue(test, pass)?
        else {
            return None;
        };
        if test != first_split
            || destination.as_local() != Some(earlier.local)
            || !earlier.projection.is_empty()
            || !source.projection.is_empty()
            || (second
                && !matches!(&tail[0].2, Cue::Enum{choice:Choice::Continue,source,..} if *source==earlier))
            || (second && *source == earlier)
            || (!second && *source != earlier)
        {
            return None;
        }
        Some(BranchDescription::Questions {
            calls,
            second,
            success,
        })
    }

    pub(in super::super) fn distinct_headings(&self, out: &mut [Proven]) {
        let mut index = None;
        for p in out {
            if p.execution.branch_description.is_some()
                || !(matches!(p.cue(),Some(Cue::All(t)) if matches!(t.as_slice(),
                    [(_,_,Cue::CallTest{value:false,..}),(_,_,Cue::CallTest{value:true,..}),(_,_,Cue::Enum{..})]
                    | [(_,_,Cue::CallTest{value:false,..}),(_,_,Cue::CallTest{value:true,..})]
                    | [(_,_,Cue::Enum{choice:Choice::Variant(_),..}),..,(_,_,Cue::Enum{choice:Choice::Continue|Choice::Residual,..})]))
                    || matches!(p.domain().witness,MarkWitness::Edge(a,_) if p.arm().is_none()
                        && matches!(p.fact(),Fact::End{..}) && matches!(self.term(a),Some(TerminatorKind::FalseEdge{..}))))
            {
                continue;
            }
            let source = index.get_or_insert_with(|| {
                let mut m = Matches::default();
                if let Some(body) = self
                    .mir
                    .source
                    .def_id()
                    .as_local()
                    .and_then(|id| self.tcx.hir_maybe_body_owned_by(id))
                {
                    m.visit_body(body)
                }
                m
            });
            let Some(d) = self
                .retested(p, source)
                .or_else(|| self.questions_on_row(p, source))
                .or_else(|| self.matched_release(p, source))
            else {
                continue;
            };
            p.execution.branch_description = Some(Box::new(d));
            let fits = |p: &Proven| {
                let (e, b) = templates::sentence(p, false);
                [e, b].iter().all(|s| s.split_whitespace().count() <= 25)
            };
            if !fits(p) {
                if let Some(BranchDescription::Retest { compact, .. }) =
                    p.execution.branch_description.as_deref_mut()
                {
                    *compact = true
                }
                if !fits(p) {
                    p.execution.branch_description = None;
                }
            }
        }
    }
}
