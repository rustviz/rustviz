//! An edge identifies one outcome of one test. To attach a condition
//! we must also account for control reaching the test in the first place.
use super::*;
use rustc_hir::{
    intravisit::{self, Visitor},
    Expr, ExprKind, MatchSource, PatKind,
};
use rustc_span::Span;
mod repeated;
mod opposed;
mod conditional_break;
mod pass_end;
mod settled;

#[derive(Default)]
struct Wildcards(Vec<(Span, Span)>, Vec<Span>, Vec<Written>,Vec<(Span,Span)>,Vec<(rustc_hir::HirId,Span)>);
struct Written {
    whole:Span,
    pattern:Span,
    guard:Option<Span>,
    value:Span,
}
impl<'v> Visitor<'v> for Wildcards {
    fn visit_expr(&mut self, e: &'v Expr<'v>) {
        if let ExprKind::If(test,_,Some(other))=e.kind {
            if !e.span.from_expansion() && !other.span.from_expansion() &&
                !test.span.from_expansion() && matches!(other.kind,ExprKind::Block(..)){
                self.3.push((test.span,other.span));
            }
        }
        if let ExprKind::Break(dest,_)=e.kind {
            if let Ok(target)=dest.target_id {
                self.4.push((target,e.span.source_callsite()));
            }
        }
        // For while and for the loop test itself supplies useful
        // exit information (false condition or exhausted iterator).
        // A break inside loop tests a value only at that break.
        if matches!(e.kind, ExprKind::Loop(_, _, rustc_hir::LoopSource::Loop, _))
            && !e.span.from_expansion()
        {
            self.1.push(e.span);
        }
        if let ExprKind::Match(_, arms, MatchSource::Normal) = e.kind {
            if !e.span.from_expansion() && arms.iter().any(|arm|arm.guard.is_some()) {
                for arm in arms {
                    if arm.pat.span.from_expansion() || arm.body.span.from_expansion()
                        || arm.guard.is_some_and(|g|g.span.from_expansion())
                        || matches!(arm.pat.kind,PatKind::Or(..)|PatKind::Wild){continue}
                    self.2.push(Written{whole:e.span,pattern:arm.pat.span,guard:arm.guard.map(|g|g.span),value:arm.body.span});
                }
            }
            if let Some(last) = arms.last() {
                if last.guard.is_none()
                    && matches!(last.pat.kind, PatKind::Wild)
                    && !e.span.from_expansion()
                    && arms
                        .iter()
                        .filter(|a| matches!(a.pat.kind, PatKind::Wild))
                        .count()
                        == 1
                {
                    self.0.push((e.span, last.body.span));
                }
            }
        }
        intravisit::walk_expr(self, e);
    }
}

type Edge = (Location, Location);

impl Compiler<'_, '_> {
    // Grow the region from which every normal successor leads to the
    // desired block. This is the least fixed point: an SCC cannot prove
    // its own exit. A completed diamond contributes no condition. If an
    // earlier branch bypasses the region, its outcome is required too.
    fn incoming_choice(&self, target: BasicBlock) -> Option<Option<Edge>> {
        let mut edges = self.entering_cuts(target)?;
        if edges.len() > 1 {
            return None;
        }
        Some(edges.pop())
    }
    pub(super) fn entering_cuts(&self, target: BasicBlock) -> Option<Vec<Edge>> {
        let mut region = BTreeSet::from([target]);
        let mut work = vec![target];
        let mut cuts = BTreeSet::new();
        while let Some(bb) = work.pop() {
            if bb == START_BLOCK {
                return Some(vec![]);
            }
            let entry = bb.start_location();
            for &from in self.prev.get(&entry)? {
                if region.contains(&from.block) || !self.real_edge(from, entry) {
                    continue;
                }
                if self.next[&from]
                    .iter()
                    .all(|&to| !self.real_edge(from, to) || region.contains(&to.block))
                {
                    region.insert(from.block);
                    work.push(from.block);
                } else {
                    cuts.insert((from, entry));
                }
            }
        }
        let edges: Vec<_> = cuts
            .into_iter()
            .filter(|(from, _)| !region.contains(&from.block))
            .collect();
        if edges.is_empty()
            || !edges.iter().all(|&(x, y)| {
                self.real_edge(x, y)
                    && matches!(self.term(x), Some(TerminatorKind::SwitchInt { .. }))
            })
        {
            return None;
        }
        Some(edges)
    }

    // The list is a conjunction in evaluation order. Several incoming
    // edges that cannot be reduced to a single completed diamond need a
    // disjunction. A suffix of that disjunction would be misleading.
    pub(super) fn prerequisites(&self, mut split: Location) -> Option<Vec<Edge>> {
        let mut choices = Vec::new();
        while let Some(edge) = self.incoming_choice(split.block)? {
            if choices.len() >= 4 || choices.contains(&edge) {
                return None;
            }
            choices.push(edge);
            split = edge.0;
        }
        choices.reverse();
        Some(choices)
    }

    pub(super) fn full_cue(&self, earlier: &[Edge], edge: Edge, cue: Cue) -> Option<Cue> {
        if earlier.is_empty() {
            return Some(cue);
        }
        if let Cue::Enum {
            choice:
                Choice::Tuple {
                    first: Some((_, a, b)),
                    ..
                },
            ..
        } = &cue
        {
            if let &[(x, y)] = earlier {
                if *a == format!("{x:?}") && *b == format!("{y:?}") {
                    return Some(cue);
                }
            }
        }
        let mut terms = Vec::new();
        for &(x, y) in earlier {
            terms.push((format!("{x:?}"), format!("{y:?}"), self.cue(x, y)?));
        }
        terms.push((format!("{:?}", edge.0), format!("{:?}", edge.1), cue));
        Some(Cue::All(terms))
    }

    // A single exit can also dominate the whole straight-line suffix.
    // If the other outcome goes back to this same test without a
    // second choice, the tested value is not a new condition on the
    // suffix. Use HIR loop identity only to distinguish the suffix
    // from operations inside the break expression.
    fn loop_suffix(
        &self,
        wild: &Wildcards,
        split: Location,
        leg: Location,
        at: Location,
    ) -> Option<Cue> {
        let test = self.mir.source_info(split).span;
        let point = self.mir.source_info(at).span.source_callsite();
        if test.is_dummy() || point.is_dummy() || test.from_expansion() {
            return None;
        }
        let mut scopes = wild.1.iter().filter(|s| s.contains(test));
        let scope = scopes.next()?;
        if scopes.next().is_some() || scope.hi() > point.lo() {
            return None;
        }
        let &[x, y] = self.next.get(&split)?.as_slice() else {
            return None;
        };
        let repeat = if leg == x {
            y
        } else if leg == y {
            x
        } else {
            return None;
        };
        let mut cursor = repeat;
        let mut seen = BTreeSet::new();
        while cursor != split {
            if !seen.insert(cursor) {
                return None;
            }
            let mut successors = self
                .next
                .get(&cursor)?
                .iter()
                .copied()
                .filter(|&z| self.real_edge(cursor, z));
            let next = successors.next()?;
            if successors.next().is_some() {
                return None;
            }
            cursor = next;
        }
        // Return cleanup can have the enclosing function's closing
        // brace as its span. Require an actual break of this very loop
        // on the chosen leg that dominates the outside point. The
        // first normal successor may still close an inner scope.
        let dom=self.mir.basic_blocks.dominators();
        if !wild.4.iter().any(|&(id,br)| {
            let rustc_hir::Node::Expr(target)=self.tcx.hir_node(id) else{return false};
            if target.span!=*scope{return false}
            self.reachable.iter().any(|&site| {
                let span=self.mir.source_info(site).span.source_callsite();
                !span.is_dummy() && br.contains(span) && leg.dominates(site,dom)
                    && site.dominates(at,dom) && !self.mir[site.block].is_cleanup &&
                    self.next[&site].iter().any(|&z|self.real_edge(site,z) && !self.mir[z.block].is_cleanup &&
                        z.dominates(at,dom))
            })
        }){return None}
        Some(Cue::LoopExit {
            repeat: format!("{repeat:?}"),
            operation: format!("{at:?}"),
        })
    }

    // A move out of the first successful ? in a destructuring
    // assignment can precede another early return. The transfer to
    // the binding names the final write. Its source operand stays
    // the witness of extraction, with the same complete route.
    pub(super) fn assignment_paths(&self, proofs: &mut [Proven]) {
        for p in proofs {
            let Fact::Handoff { delivery: d } = &p.fact else { continue };
            let Recipient::Binding { root, .. } = &d.destination else { continue };
            if d.parcel.is_some() { continue }
            p.execution.destructuring = p.route().iter().any(|&step| {
                let Some((dest, _)) = self.assignment(step) else { return false };
                if dest.as_local().is_none() { return false }
                let Some(id) = self.mir.local_decls[dest.local].source_info.scope
                    .lint_root(&self.mir.source_scopes) else { return false };
                matches!(self.tcx.hir_node(id), rustc_hir::Node::Pat(_))
                    && self.tcx.hir_parent_iter(id).find_map(|(_, n)| match n {
                        rustc_hir::Node::LetStmt(s) =>
                            Some(matches!(s.source, rustc_hir::LocalSource::AssignDesugar)),
                        _ => None,
                    }) == Some(true)
            });
            if !p.execution.destructuring || !d.extracted || !d.source_side
                || !matches!(d.origin, ItemOrigin::Projection { .. }) || d.mode!=Pass::Move
                || d.selector.is_some() || p.contrast.is_some() || p.both.is_some()
            {
                continue;
            }
            let (Some(first), Some(end)) = (p.arm, p.delivery()) else { continue };
            let Some((dest, Rvalue::Use(Operand::Move(_)))) = self.assignment(end) else { continue };
            if PlaceId::new(self.tcx, *dest)!=*root { continue }
            let Some(last) = self.branch(end) else { continue };
            if first==last { continue }
            let Some(prior) = self.prerequisites(last.0) else { continue };
            if !prior.contains(&first) { continue }
            let Some(label) = self.cue(last.0,last.1)
                .and_then(|cue| self.full_cue(&prior,last,cue)) else { continue };
            p.arm = Some(last);
            p.cue = Some(label);
        }
    }

    // A break or return can select its value in a nested conditional.
    // The inner choice controls which slot is still initialized. The
    // outer choice controls *when* we check it and leave the scope.
    // Require the same local on two distinct normal epilogues, one
    // forced by each leg, before qualifying a drop or its StorageDead.
    fn paired_exit(&self, p: &Proven, at: Location, (split, leg): Edge) -> Option<()> {
        let (place, storage) = match &p.fact {
            Fact::StorageEnd { place, parameter: false, .. } => (place, true),
            Fact::Drop {
                place, decision: DropDecision::Direct, flag: true,
                temporary: false, exit: None, leg: None, ..
            } => (place, false),
            _ => return None,
        };
        if !place.id.projection.is_empty() {
            return None;
        }
        let local = place.id.local;
        let drops = scope_exit::direct_drops(self.mir, local);
        if drops.len() != 2 {
            return None;
        }
        let mut selected = false;
        let mut opposite = false;
        for drop in drops {
            let end = self.scope_after_drop(local, drop)?;
            if (if storage { end } else { drop }) == at {
                selected = self.forces_test(leg.block, drop.block);
            } else {
                let (test, other) = self.branch(drop)?;
                opposite = test == split && other != leg && self.real_edge(test, other)
                    && self.forces_test(other.block, drop.block);
            }
        }
        (selected && opposite).then_some(())
    }

    // Identify the last necessary choice before a completed diamond.
    // A second entrance prevents attributing the exit to just one arm.
    fn scope_choice(&self, p: &Proven) -> Option<Edge> {
        let storage = matches!(p.fact, Fact::StorageEnd { parameter: false, .. });
        if !storage && !matches!(p.fact, Fact::Drop { flag: true, .. }) {
            return None;
        }
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else { return None };
        if self.mir[at.block].is_cleanup || p.departure.is_some() || p.contrast.is_some()
            || p.both.is_some() || p.capture.is_some() || p.approach.is_some() {
            return None;
        }
        let edge @ (split, leg) = self.incoming_choice(at.block)??;
        if !self.forces_test(leg.block, at.block) {
            return None;
        }
        match self.cue(split, leg)? {
            Cue::Enum { choice: Choice::Continue | Choice::Residual, .. } if storage => {}
            Cue::Boolean { .. } => {
                self.paired_exit(p, at, edge)?;
                // A named return is more precise than its outer condition.
                // Use the same MIR return writes and written exits as the
                // scope caption. The physical dots are not placed yet.
                if storage && self.retiring_sites(at, |r| self.rows.get(&r).map(|v| v.0)).is_some() {
                    return None;
                }
            }
            _ => return None,
        }
        Some(edge)
    }

    pub(super) fn selected_operation(&self, p:&Proven, (split,leg):Edge)->Option<Location>{
        let at = match p.domain.witness {
            MarkWitness::Point(c) => origin(c),
            MarkWitness::Edge(a, b) if a == split && b == leg => leg,
            MarkWitness::Edge(a, _) => a,
            _ => return None,
        };
        // A producer precedes its selected extraction, and a
        // shared drop can follow several departure edges. In those
        // cases qualify the proved extraction or exit, respectively.
        let at = match &p.fact {
            Fact::Handoff { delivery } if p.execution.destructuring && delivery.extracted
                && delivery.source_side && delivery.selector.is_none()
                && p.delivery().is_some_and(|end| self.branch(end)==Some((split,leg))) =>
                p.delivery()?,
            Fact::Handoff { delivery } => delivery
                .selector
                .map(|i| delivery.selection[i])
                .unwrap_or(at),
            Fact::Result {
                via: ResultPath::Payload { .. },
                ..
            } => p.delivery().unwrap_or(at),
            Fact::End {
                link: Some(EndLink::Departure { .. }),
                ..
            }
            | Fact::CallerBoundary {
                boundary: Boundary::UnusedReturn { .. },
                ..
            } => p.departure.unwrap_or(at),
            Fact::Drop { .. } if self.branch(at).is_none() => p.departure.unwrap_or(at),
            _ => at,
        };
        // Require the selected edge on this occurrence, even when
        // an endpoint, transfer or cleanup rewrote the witness.
        if !self.real_edge(split, leg)
            || !(matches!(p.domain.witness,MarkWitness::Edge(a,b) if a==split && b==leg)
                || self.branch(at) == Some((split, leg))
                || self.scope_choice(p) == Some((split,leg)))
        {
            return None;
        }
        Some(at)
    }

    pub(super) fn qualify_paths(&self, facts: &mut [Proven]) {
        let mut prior = BTreeMap::new();
        let mut wild = Wildcards::default();
        if let Some(id) = self.mir.source.def_id().as_local() {
            wild.visit_expr(self.tcx.hir_body_owned_by(id).value);
        }
        for p in facts {
            if p.arm.is_none() && p.cue.is_none() {
                if let Some(edge) = self.scope_choice(p) {
                    let cue = self.cue(edge.0, edge.1);
                    p.arm = Some(edge);
                    p.cue = cue;
                }
            }
            let Some((split, leg)) = p.arm else { continue };
            let before = prior
                .entry(split)
                .or_insert_with(|| self.prerequisites(split));
            let saved = p.cue.take();
            let Some(at)=self.selected_operation(p,(split,leg)) else { continue };
            let Some(last) = saved else { continue };
            if matches!(before,Some(v) if v.is_empty())
                && matches!(last, Cue::Comparison { .. } | Cue::Boolean { .. })
                && p.contrast.is_none()
            {
                if let Some(suffix) = self.loop_suffix(&wild, split, leg, at) {
                    p.cue = Some(suffix);
                    continue;
                }
            }
            if !matches!(before,Some(v) if v.is_empty())
                && matches!(
                    last,
                    Cue::Pattern {
                        otherwise: true,
                        ..
                    }
                )
            {
                let test = self.mir.source_info(split).span;
                let point = self.mir.source_info(at).span;
                // Identify an arm by the compiler's expression identity.
                // The MIR itself still decides placement. Never infer
                // a wildcard from a switch's 'otherwise' edge.
                if !point.is_dummy()
                    && !point.from_expansion()
                    && !test.is_dummy()
                    && wild
                        .0
                        .iter()
                        .filter(|(m, a)| m.contains(test) && a.contains(point))
                        .count()
                        == 1
                {
                    p.cue = Some(Cue::Wildcard {
                        operation: format!("{at:?}"),
                    });
                    continue;
                }
            }
            p.cue = before.as_ref().and_then(|edges| self.full_cue(edges, (split, leg), last));
            // Replace a *whole*, negative condition only. A false
            // sub-test of && or a guard is not itself an else branch.
            if matches!(p.cue,Some(Cue::Comparison{value:false,..}|Cue::Boolean{value:false,..}))
                && p.contrast.is_none() && p.departure.is_none() && self.forces_test(leg.block,at.block) {
                let test=self.mir.source_info(split).span;
                let here=self.mir.source_info(at).span.source_callsite();
                // The successor often starts with StorageDead for
                // temporaries belonging to the comparison itself.
                let mut start=leg;
                while self.mir[start.block].statements.get(start.statement_index)
                    .is_some_and(|s|matches!(s.kind,StatementKind::StorageDead(_)|StatementKind::Nop)){
                    start=start.successor_within_block();
                }
                let first=self.mir.source_info(start).span.source_callsite();
                p.execution.else_branch=!test.from_expansion() && !test.is_dummy() && !here.is_dummy() &&
                    wild.3.iter().filter(|(cond,other)|cond.source_equal(test) &&
                        other.contains(here) && other.contains(first)).count()==1;
            }
            // A short, unambiguous guard arm is a presentation of
            // the same complete path certificate. Keep its tests so
            // the independent forward replay can reject a missing
            // prerequisite. Never label evaluation *of* the guard as
            // the selected arm.
            if p.contrast.is_some() || wild.2.is_empty() {continue}
            if let (Some(path),Some(prerequisites))=(&p.cue,before.as_ref()) {
                let test=self.mir.source_info(split).span;
                let here=self.mir.source_info(at).span;
                if here.from_expansion() || test.from_expansion() || here.is_dummy()
                    || !self.forces_test(leg.block,at.block){continue}
                let mut candidates=wild.2.iter().filter(|w|
                    w.whole.contains(test)
                    && prerequisites.iter().all(|(s,_)|w.whole.contains(self.mir.source_info(*s).span))
                    && match w.guard {
                        Some(g)=> g.source_equal(test) && (w.value.contains(here)||w.pattern.contains(here))
                            && matches!(path,Cue::Comparison{value:true,..}|Cue::Boolean{value:true,..}),
                        None=>w.value.contains(here) && !w.value.contains(test)
                            && matches!(path,Cue::All(..)),
                    });
                let Some(w)=candidates.next() else{continue};
                if candidates.next().is_some(){continue}
                let span=w.guard.map_or(w.pattern,|g|w.pattern.to(g));
                let sm=self.tcx.sess.source_map();
                let Ok(label)=sm.span_to_snippet(span) else{continue};
                if label.is_empty() || label.len()>34 || label.split_whitespace().count()>6
                    || !label.chars().all(|c|c.is_alphanumeric()||" _()<>!=+-".contains(c)){continue}
                let same=wild.2.iter().filter(|a|a.whole==w.whole &&
                    sm.span_to_snippet(a.guard.map_or(a.pattern,|g|a.pattern.to(g))).ok().as_ref()==Some(&label)).count();
                if same==1 {
                    p.cue=Some(Cue::WrittenArm{operation:at,label,path:Box::new(path.clone())});
                }
            }
        }
    }
}

// Binding occurrences in or-patterns can carry the same HIR
// binding ID. Names do not select an alternative. Require the
// actual projected read in the arm and a compiler binding span.
// Never infer an ordinal from duplicated binding spans.
#[derive(Default)]
struct Forms {
    bindings: Vec<Span>,
    references: Vec<(Span, rustc_hir::HirId)>,
    choices: Vec<(Span, Vec<Span>)>,
    arms: Vec<(Span, Span, ArmLabel)>,
    depth: usize,
}
impl Forms {
    fn alternative(&self, at: Span) -> Option<usize> {
        // A nested disjunction or an @ binding can have several
        // containing patterns. Do not assign an ordinal in that case.
        let mut bindings = self.bindings.iter().filter(|s| s.contains(at));
        let binding = *bindings.next()?;
        if bindings.next().is_some() || binding.from_expansion() {
            return None;
        }
        let mut enclosing = self.choices.iter().filter(|(s, _)| s.contains(binding));
        let (whole, parts) = enclosing.next()?;
        if enclosing.next().is_some() || whole.from_expansion() || parts.len() < 2
            || parts.iter().any(|s| s.is_dummy() || s.from_expansion() || !whole.contains(*s))
            || parts.windows(2).any(|pair| pair[0].hi() > pair[1].lo())
        {
            return None;
        }
        let mut hits = parts.iter().enumerate().filter(|(_, s)| s.contains(binding));
        let (i, _) = hits.next()?;
        hits.next().is_none().then_some(i + 1)
    }
}

/// One MIR binding can give rise to a move, a partial-move
/// consequence and several deliveries of the value and its fields.
/// Tie them to the verified binding occurrence, never its name.
pub(super) fn binding_effects(out: &mut [Proven]) {
    let mut choices = BTreeMap::new();
    for p in out.iter() {
        let Some((at, n)) = p.execution.pattern_choice else { continue };
        choices.entry(at).and_modify(|v| {
            if *v != Some(n) { *v = None; }
        }).or_insert(Some(n));
    }
    if choices.is_empty() {
        return;
    }
    for p in out {
        let at = match (&p.fact, &p.domain.witness) {
            // This move into the tuple precedes the choice. Only
            // its eventual destination depends on the alternative.
            (Fact::Handoff { delivery: d }, MarkWitness::Point(Cut::At(read)))
                if d.extracted && d.source_side && d.or_pattern.is_none()
                    && d.read == *read && d.definitions.is_empty()
                    && matches!(d.origin, ItemOrigin::Binding { mode: Pass::Move, .. })
                    && matches!(d.destination, Recipient::Binding { .. }) => p.delivery(),
            (Fact::Move { .. } | Fact::Copy { .. } | Fact::PartTaken { .. },
                MarkWitness::Point(Cut::At(at) | Cut::AfterNormal(at))) => Some(*at),
            _ => continue,
        };
        if let Some(at) = at {
            p.execution.pattern_choice = choices.get(&at).copied().flatten().map(|n| (at, n));
        }
    }
}

impl<'v> Visitor<'v> for Forms {
    fn visit_pat(&mut self, p: &'v rustc_hir::Pat<'v>) {
        if self.depth != 0 && matches!(p.kind, PatKind::Binding(..)) {
            self.bindings.push(p.span);
            if let PatKind::Binding(mode, id, _, None) = p.kind {
                if matches!(mode.0, rustc_hir::ByRef::Yes(..)) {
                    self.references.push((p.span, id));
                }
            }
        }
        if let PatKind::Or(parts) = p.kind {
            self.choices.push((p.span, parts.iter().map(|p| p.span).collect()));
        }
        let inc = usize::from(matches!(p.kind, PatKind::Or(..)));
        self.depth += inc;
        intravisit::walk_pat(self, p);
        self.depth -= inc;
    }
    fn visit_expr(&mut self, e: &'v Expr<'v>) {
        match e.kind {
            ExprKind::If(_, _, Some(last)) if !e.span.from_expansion() => {
                self.arms.push((e.span, last.span, ArmLabel::Else))
            }
            ExprKind::Match(_, arms, MatchSource::Normal) if !e.span.from_expansion() => {
                if let Some(last) = arms.last() {
                    if last.guard.is_none()
                        && matches!(last.pat.kind, PatKind::Wild)
                        && arms
                            .iter()
                            .filter(|a| matches!(a.pat.kind, PatKind::Wild))
                            .count()
                            == 1
                    {
                        self.arms.push((e.span, last.body.span, ArmLabel::Wildcard))
                    }
                }
            }
            _ => (),
        }
        intravisit::walk_expr(self, e)
    }
}
impl Compiler<'_, '_> {
    fn forms(&self) -> Option<Forms> {
        let mut v = Forms::default();
        v.visit_body(
            self.tcx
                .hir_maybe_body_owned_by(self.mir.source.def_id().as_local()?)?,
        );
        Some(v)
    }
    // Both stores must be occurrences of one HIR binding on opposite
    // sides of the same disjunction. Equal display names are insufficient.
    pub(super) fn reference_choices(&self, stores: [Location; 2]) -> Option<()> {
        let forms = self.forms()?;
        let identify = |at| {
            let span = self.mir.source_info(at).span;
            if span.is_dummy() || span.is_empty() || span.from_expansion() {
                return None;
            }
            let ordinal = forms.alternative(span)?;
            let &(binding, id) = forms.references.iter().find(|(s, _)| s.contains(span))?;
            let (whole, parts) = forms.choices.iter().find(|(s, _)| s.contains(binding))?;
            (parts.len() == 2).then_some((id, *whole, ordinal))
        };
        let (id, whole, first) = identify(stores[0])?;
        let (other, pattern, second) = identify(stores[1])?;
        (id == other && whole == pattern && first != second).then_some(())
    }

    pub(super) fn or_binding(&self, at: Location) -> Option<(String, Option<usize>)> {
        let (target, r) = self.assignment(at)?;
        match r {
            Rvalue::Use(o) => {
                self.passing(o)?;
            }
            Rvalue::Ref(_, _, q) => {
                let loan = self.at_issue(at)?;
                if loan.source.id != PlaceId::new(self.tcx, *q)
                    || loan.receiver.as_ref() != self.named(*target).as_ref()
                {
                    return None;
                }
            }
            _ => return None,
        }
        let span = self.mir.source_info(at).span;
        let forms = self.forms()?;
        if span.is_dummy()
            || span.from_expansion()
            || !forms.bindings.iter().any(|s| s.contains(span))
        {
            return None;
        }
        Some((format!("{at:?}"), forms.alternative(span)))
    }

    // A certified Store already proves the destination and its type.
    // Its position in a disjunction does not depend on whether the
    // source of the loan has a single displayable name.
    pub(super) fn ref_alternative(&self, at: Location, l: Local) -> Option<usize> {
        let (dest, Rvalue::Ref(..)) = self.assignment(at)? else { return None };
        let span = self.mir.source_info(at).span;
        if !self.reachable.contains(&at) || dest.as_local() != Some(l)
            || span.is_dummy() || span.from_expansion()
        {
            return None;
        }
        self.forms()?.alternative(span)
    }
    // Certify the complete disjunction, including guard failures.
    // There is no privileged "last" switch when several edges enter
    // the same arm. Name the source arm only when its expression is
    // unambiguous and encompasses the actual MIR operation.
    pub(super) fn completed_join(&self, at: Location) -> Option<Cue> {
        // Non-dominating earlier writes can make a later, common
        // replacement look like an alternative. Prove that the
        // operation is reached from entry on *all* normal paths,
        // then find its actual merge (not an imaginary predecessor).
        if !self.reachable.contains(&at) || !self.entering_cuts(at.block)?.is_empty() {
            return None;
        }
        let mut cursor = at;
        for _ in 0..self.next.len() {
            if cursor == START_BLOCK.start_location() {
                return None;
            }
            let incoming: Vec<_> = self
                .prev
                .get(&cursor)?
                .iter()
                .copied()
                .filter(|&x| self.reachable.contains(&x) && self.real_edge(x, cursor))
                .collect();
            if incoming.len() > 1 {
                return Some(Cue::AfterJoin {
                    target: format!("{at:?}"),
                    join: format!("{cursor:?}"),
                    incoming: incoming.into_iter().map(|x| format!("{x:?}")).collect(),
                });
            }
            let &[prev] = incoming.as_slice() else {
                return None;
            };
            if !self.only_return(prev, cursor) {
                return None;
            }
            cursor = prev;
        }
        None
    }
    // The two paths to the tail of a loop can come from *different*
    // tests. Find the full frontier and order the alternatives by
    // control flow. A forward replay checks short circuiting and the
    // other exit before either one can appear in a caption.
    pub(super) fn fallthrough(&self, p: &Proven) -> Option<Cue> {
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return None;
        };
        let local = match &p.fact {
            Fact::StorageEnd {
                place,
                parameter: false,
                initialized: Some(true),
            }
            | Fact::Drop {
                place,
                temporary: false,
                exit: None,
                scope_resource: Some(_),
                ..
            } if place.id.projection.is_empty() => place.id.local,
            Fact::Drop {
                place,
                temporary: false,
                exit: Some(_),
                flag: true,
                ..
            } if place.id.projection.is_empty()
                && self.scope_after_drop(place.id.local, at).is_some() =>
            {
                place.id.local
            }
            _ => return None,
        };
        if p.arm.is_some()
            || p.cue.is_some()
            || p.capture.is_some()
            || p.expansion.is_some()
            || p.contrast.is_some()
            || p.both.is_some()
            || p.departure.is_some_and(|q| {
                !matches!(p.fact, Fact::Drop { flag: true, .. }) || self.run(q, at).is_none()
            })
            || !self.reachable.contains(&at)
            || self.mir[at.block].is_cleanup
            || self
                .uses
                .storage
                .iter()
                .filter(|&&(l, x)| {
                    l == local && self.reachable.contains(&x) && !self.mir[x.block].is_cleanup
                })
                .take(2)
                .count()
                != 2
        {
            return None;
        }
        let edges = self.entering_cuts(at.block)?;
        let ordered = |(x, y): Edge, (z, _): Edge| {
            self.branch(z)
                .is_some_and(|(test, leg)| test == x && leg != y)
        };
        let (first, second) = match edges.as_slice() {
            &[a] => (a, None),
            &[a, b] if ordered(a, b) && !ordered(b, a) => (a, Some(b)),
            &[a, b] if ordered(b, a) && !ordered(a, b) => (b, Some(a)),
            _ => return None,
        };
        let (test, arrival) = self.branch(first.0)?;
        if let Some(last)=second {
            let selected=[(test,arrival),first,last];
            let spans=selected.map(|(at,_)|self.mir.source_info(at).span);
            if let Some(&(_,condition))=self.extents.chains.iter().find(|(parts,_)|
                parts.iter().zip(spans).all(|(a,b)|a.source_equal(b))) {
                self.check_chain_end(p,condition,selected)?;
                return Some(Cue::FailedChain{condition,
                    selections:selected.map(|(x,y)|(format!("{x:?}"),format!("{y:?}")))})
            }
        }
        if self.checked_next((test, arrival), true).is_none()
            && (second.is_none() || !self.loop_headers().0.contains(&self.mir.source_info(test).span))
        {
            return None;
        }
        let arm = |(split, leg): Edge| {
            let q = self.single_cue(split, leg)
                .or_else(|| self.tested_call((split, leg)))?;
            templates::alternative(&q)?;
            Some((format!("{split:?}"), format!("{leg:?}"), q))
        };
        let mut arms = vec![arm(first)?];
        if let Some(b) = second {
            arms.push(arm(b)?);
        }
        let cue = Cue::PassExits {
            test,
            arrival,
            arms,
        };
        self.check_alternatives(p, &cue, first, second)?;
        Some(cue)
    }

    pub(super) fn path_union(&self, at: Location) -> Option<Cue> {
        if !self.reachable.contains(&at) {
            return None;
        }
        let cuts = self.entering_cuts(at.block)?;
        if cuts.is_empty() {
            return None;
        }
        let point = self.mir.source_info(at).span;
        let mut arms = self.forms()?.arms.into_iter().filter(|(whole, part, _)| {
            !point.is_dummy()
                && !point.from_expansion()
                && part.contains(point)
                && cuts
                    .iter()
                    .all(|(split, _)| whole.contains(self.mir.source_info(*split).span))
        });
        let label = arms
            .next()
            .and_then(|(_, _, l)| arms.next().is_none().then_some(l))
            .or_else(|| {
                // The incoming region already includes both sides of
                // each completed diamond. Qualify it from the
                // iterator or a single further test on this pass.
                let &[head] = cuts.as_slice() else { return None };
                let pass=self.pass_condition(head)?;
                let Cue::ForPass { item:true, condition, .. } = &pass else {return None};
                if let Some(test)=condition {
                    if templates::alternative(test)?.split_whitespace().count()>3 {return None}
                }
                (self.forces_test(head.1.block,at.block) && self.setup_dominates(head.1,at))
                    .then_some(ArmLabel::Pass(Box::new(pass)))
            });
        let edges = cuts
            .into_iter()
            .map(|(a, b)| (format!("{a:?}"), format!("{b:?}")))
            .collect();
        Some(Cue::Frontier {
            target: format!("{at:?}"),
            edges,
            label,
        })
    }
}

impl Compiler<'_, '_> {
    // Locate natural loop headers by rustc dominance and a real
    // backedge. HIR supplies the extent, never the edge identity.
    pub(super) fn loop_boundaries(&self,rows:&marks::Rows)->Vec<(usize,usize,Location)> {
        use crate::row_space::RowOf;
        let mut wild=Wildcards::default();
        let mut out=vec![];
        let Some(id)=self.mir.source.def_id().as_local() else{return out};
        wild.visit_expr(self.tcx.hir_body_owned_by(id).value);
        if wild.1.is_empty(){return out}
        let dom=self.mir.basic_blocks.dominators();
        for (&head,preds) in &self.prev {
            if head.statement_index!=0 || !self.reachable.contains(&head) ||
                !preds.iter().any(|&p| self.real_edge(p,head) && self.reachable.contains(&p)
                    && dom.dominates(head.block,p.block)) {continue}
            let span=self.mir.source_info(head).span.source_callsite();
            if let Some(scope)=wild.1.iter().filter(|s|s.contains(span)).min_by_key(|s|s.hi()-s.lo()) {
                if let (Some(&(a,_)),Some(&(b,_)))=(rows.get(&self.tcx.row_of(*scope).0),rows.get(&self.tcx.end_row_of(*scope).0)) {
                    out.push((a,b,head));
                }
            }
        }
        out
    }

    pub(super) fn after_break(&self, head:Location, run:&BTreeSet<Location>)->Option<Location>{
        let id=self.mir.source.def_id().as_local()?;
        let mut wild=Wildcards::default();
        wild.visit_expr(self.tcx.hir_body_owned_by(id).value);
        let span=|q|self.mir.source_info(q).span.source_callsite();
        let scope=wild.1.iter().filter(|s|s.contains(span(head))).min_by_key(|s|s.hi()-s.lo())?;
        let breaks=wild.4.iter().filter_map(|&(id,br)|{
            let rustc_hir::Node::Expr(target)=self.tcx.hir_node(id) else{return None};
            (target.span==*scope).then_some(br)
        }).collect::<Vec<_>>();
        // Walk backwards to a cut through explicit, targeted breaks.
        // No history via a return epilogue can justify the heading.
        run.iter().copied().find(|&at|{
            let point=span(at);
            if point.is_dummy() || point.lo()<scope.hi() || !self.beyond_loop(head,at){return false}
            let mut hit=false;
            let mut work=vec![at];
            let mut seen=BTreeSet::new();
            while let Some(q)=work.pop(){
                if q==head || q==START_BLOCK.start_location(){return false}
                if !seen.insert(q){continue}
                for &prev in self.prev.get(&q).into_iter().flatten(){
                    if !self.real_edge(prev,q) || self.mir[prev.block].is_cleanup{continue}
                    let s=span(prev);
                    if !s.is_dummy() && breaks.iter().any(|br|br.contains(s)){
                        hit=true;
                    }else{work.push(prev)}
                }
            }
            hit
        })
    }

    pub(super) fn beyond_loop(&self,head:Location,at:Location)->bool {
        self.reachable.contains(&at) &&
            self.mir.basic_blocks.dominators().dominates(head.block,at.block) &&
            !self.repeats_test(head,at)
    }

    pub(super) fn repeats_test(&self,head:Location,at:Location)->bool {
        let mut seen=BTreeSet::new();
        let mut work=vec![at];
        while let Some(t)=work.pop(){
            if t==head{return true}
            if seen.insert(t){
                work.extend(self.next.get(&t).into_iter().flatten().copied().filter(|&u|self.real_edge(t,u)))
            }
        }
        false
    }
}


impl Compiler<'_, '_>{
    // While and while-let lower to a test inside a desugared loop.
    // Require the exact test, and a single path from the chosen leg
    // to this event. An early break, continue or inner switch before
    // the event defeats "on each pass".
    fn loop_headers(&self) -> (Vec<Span>, Vec<(Span, bool)>) {
        #[derive(Default)]
        struct Headers {
            conditions: Vec<Span>,
            loops: Vec<(Span, bool)>,
            depth: usize,
        }
        impl<'v> Visitor<'v> for Headers{
            fn visit_expr(&mut self,e:&'v Expr<'v>){
                let loop_node = matches!(e.kind, ExprKind::Loop(..));
                if let ExprKind::Loop(_, _, kind, _) = e.kind {
                    let nested_for = kind == rustc_hir::LoopSource::ForLoop && self.depth != 0;
                    self.loops.push((e.span.source_callsite(), nested_for));
                    self.depth += 1;
                }
                if let ExprKind::Loop(block,_,rustc_hir::LoopSource::While,_)=e.kind {
                    if let Some(ExprKind::If(cond,_,Some(_)))=block.expr.map(|e|e.kind){
                        let mut test=cond;
                        while let ExprKind::DropTemps(inner)=test.kind{test=inner}
                        let span=match test.kind{
                            ExprKind::Let(bind)=>bind.pat.span,
                            _=>test.span,
                        };
                        if !span.from_expansion(){self.conditions.push(span)}
                    }
                }
                intravisit::walk_expr(self,e);
                if loop_node { self.depth -= 1; }
            }
        }
        let mut tests=Headers::default();
        if let Some(b)=self.tcx.hir_maybe_body_owned_by(self.mir.source.def_id().expect_local()){
            tests.visit_body(b);
        }
        (tests.conditions, tests.loops)
    }

    // A drop on the enclosing brace can be reached via an inner
    // iterator's None edge. Identify that iterator by its call and
    // HIR loop, before converting a source position to a panel line.
    fn loop_exhaustion(
        &self,
        edge: Edge,
        loops: &[(Span, bool)],
        rows: &marks::Rows,
        at: Option<Location>,
    ) -> Option<NestedLoop> {
        use crate::row_space::RowOf;
        if loops.len() < 2 { return None; }
        let test = self.mir.source_info(edge.0).span;
        if !test.is_desugaring(rustc_span::DesugaringKind::ForLoop) { return None; }
        let call = self.checked_next(edge, false)?;
        let scope = self.mir.source_info(call).span.source_callsite();
        if scope.is_dummy() || !scope.source_equal(test.source_callsite()) { return None; }
        let mut matching = loops.iter().filter(|(span,_)| span.source_equal(scope));
        let nested = matching.next()?.1;
        if matching.next().is_some() { return None; }
        if !nested {
            // A value taken as input to the next loop can still
            // depend on the preceding loop's None edge. Name the
            // iterator whose next() returned None, even when this
            // hover is already inside a different loop's span.
            let here = self.mir.source_info(at?).span.source_callsite();
            if here.is_dummy() || !loops.iter().any(|(later, _)| {
                scope.hi() <= later.lo() && later.contains(here)
            }) {
                return None;
            }
        }
        let row = self.tcx.row_of(scope);
        if loops.iter().filter(|(span,_)| self.tcx.row_of(*span) == row).count() == 1 {
            if let Some(&(line,_)) = rows.get(&row.0) {
                return Some(NestedLoop::Line(line));
            }
        }
        // The compiler can still distinguish these on a single line.
        (nested && loops.len() == 2).then_some(NestedLoop::Inner)
    }

    fn while_path(&self,p:&Proven,split:Location,leg:Location)->bool{
        if p.contrast.is_some() || p.departure.is_some() || p.approach.is_some()
            || !self.real_edge(split,leg) || self.beyond_loop(split,leg){return false}
        let normal=|x:Location,y:Location|self.real_edge(x,y) && !self.mir[y.block].is_cleanup && !self.invalid_choice(y);
        let exits=self.next.get(&split).into_iter().flatten().copied().filter(|&z|z!=leg && normal(split,z)).collect::<Vec<_>>();
        if exits.is_empty() || !exits.iter().all(|&z|self.beyond_loop(split,z)){return false}
        let mut on_leg=BTreeSet::new();
        let mut here=leg;
        while here!=split && on_leg.insert(here) {
            let mut next=self.next.get(&here).into_iter().flatten().copied().filter(|&y|normal(here,y));
            let Some(only)=next.next() else{break};
            if next.next().is_some(){break}
            here=only;
        }
        match p.domain.witness{
            MarkWitness::Point(c)=>on_leg.contains(&origin(c)),
            MarkWitness::Edge(x,y)=>on_leg.contains(&x) && on_leg.contains(&y)
                // The producer of a result precedes the discriminant.
                // Its projected transfer must follow the test.
                || matches!(p.fact,Fact::Result{..}) && p.route.iter().any(|q|on_leg.contains(q)),
            _=>false
        }
    }

    // A tested expression can be the only normal way forward. Retain
    // its full certificate. Elide its qualifier only when there is
    // no competing occurrence of that line. A break or a shared
    // cleanup at the same source location blocks this proof.
    fn loop_scope_exit(&self, p:&Proven, split:Location,leg:Location)->bool{
        let place=match &p.fact{
            Fact::StorageEnd{place,..}=>place,
            Fact::Drop{place,decision:DropDecision::Direct,exit:None,temporary:false,flag:false,scope_resource:Some(true),..}=>place,
            _=>return false,
        };
        let MarkWitness::Point(Cut::At(at))=p.domain.witness else{return false};
        let dropping=matches!(p.fact,Fact::Drop{..});
        if dropping && !matches!(self.term(at),Some(TerminatorKind::Drop{place:q,replace:false,..}) if q.as_local()==Some(place.id.local)){return false}
        if !self.real_edge(split,leg) || self.branch(at)!=Some((split,leg))
            || !self.beyond_loop(split,at) || !self.beyond_loop(split,leg)
            || p.contrast.is_some() || p.approach.is_some() || p.departure.is_some(){return false}
        let span=self.mir.source_info(at).span;
        if span.is_dummy() || span.from_expansion() ||
            !self.tcx.sess.source_map().span_to_snippet(span).is_ok_and(|s|s=="}"){return false}
        let normal=|x:Location,y:Location|self.real_edge(x,y) && !self.mir[y.block].is_cleanup && !self.invalid_choice(y);
        // Prove the other leg can repeat this very test. Do not
        // describe a returning match arm as loop exhaustion.
        let mut repeat=false;
        let mut seen=BTreeSet::new();
        let mut work=self.next.get(&split).into_iter().flatten().copied()
            .filter(|&q|q!=leg && normal(split,q)).collect::<Vec<_>>();
        while let Some(x)=work.pop(){
            if x==split {repeat=true;continue}
            if x==leg || x==at || matches!(self.term(x),Some(TerminatorKind::Return)){return false}
            if seen.insert(x){work.extend(self.next.get(&x).into_iter().flatten().copied().filter(|&q|normal(x,q)))}
        }
        if !repeat{return false}
        // Every normally terminating execution goes through this
        // StorageDead. There is no competing end of the same local.
        let dom=self.mir.basic_blocks.dominators();
        let mut found=false;
        for &x in &self.reachable {
            if self.mir[x.block].is_cleanup{continue}
            if matches!(self.term(x),Some(TerminatorKind::Return)){
                if !dom.dominates(at.block,x.block){return false}
                found=true;
            }
            if dropping {
                if x!=at && matches!(self.term(x),Some(TerminatorKind::Drop{place:q,..}) if q.local==place.id.local){return false}
                continue
            }
            if x!=at && self.mir[x.block].statements.get(x.statement_index)
                .is_some_and(|s|matches!(s.kind,StatementKind::StorageDead(l) if l==place.id.local)){return false}
        }
        found
    }

    // "n == 3 and n == 6" can refer to two different values of n.
    // Retain the complete condition chain for the entry proof. Use
    // a pass-relative heading only with a separate proof that the
    // current body always visits this test and the selected leg
    // always reaches this operation. A nested if may bypass a test.
    fn pass_heading(
        &self,
        p: &Proven,
        edge: Edge,
        headers: &[Span],
        loops: &[(Span, bool)],
    ) -> Option<PassHeading> {
        let (split, leg) = edge;
        let Some(Cue::All(terms)) = &p.cue else {
            return None;
        };
        if loops.is_empty()
            || p.contrast.is_some()
            || p.both.is_some()
            || !matches!(
                terms.last()?.2,
                Cue::Comparison {
                    written: Some(_),
                    ..
                } | Cue::Boolean { .. }
            )
        {
            return None;
        }
        let here = self.mir.source_info(split).span;
        if here.from_expansion() || here.is_dummy() {
            return None;
        }
        let at = self.selected_operation(p, edge)?;
        let (prior, entered) = self.incoming_choice(split.block)??;
        let [.., (a, b, previous), _] = terms.as_slice() else {
            return None;
        };
        if a != &format!("{prior:?}")
            || b != &format!("{entered:?}")
            || !self.forces_test(entered.block, split.block)
            || !self.forces_test(leg.block, at.block)
        {
            return None;
        }
        let earlier = self.mir.source_info(prior).span;
        let scope = loops
            .iter()
            .map(|v| v.0)
            .filter(|s| s.contains(here))
            .min_by_key(|s| s.hi() - s.lo())?;
        if scope.contains(earlier) {
            // Two tests can rule out specific passes. Both must read
            // the value from the start of this iteration, even if
            // that value changes before reaching the tooltip.
            if let [(start, body, _), (_, _, Cue::Comparison {
                condition: Some((left, "!=", lo)), ..
            }), (_, _, Cue::Comparison {
                condition: Some((right, "!=", hi)), ..
            })] = terms.as_slice() {
                let (test, enter) = self.incoming_choice(prior.block)??;
                let head = self.mir.source_info(test).span;
                if left.id == right.id && left.name == right.name && lo != hi
                    && !lo.is_empty() && !hi.is_empty()
                    && lo.bytes().chain(hi.bytes()).all(|b| b.is_ascii_digit())
                    && matches!(self.mir.local_decls[left.id.local].ty.kind(),ty::Uint(_)|ty::Int(_))
                    && headers.contains(&head) && scope.contains(head)
                    && *start == format!("{test:?}") && *body == format!("{enter:?}")
                    && self.real_edge(test, enter) && !self.beyond_loop(test, enter)
                    && self.setup_dominates(enter, prior) && self.setup_dominates(entered, split)
                    && self.forces_test(enter.block, prior.block)
                    && self.same_scalar(enter, prior, &left.id)
                    && self.same_scalar(entered, split, &right.id)
                    && self.next.get(&test)?.iter().any(|&q| q != enter
                        && self.real_edge(test, q) && self.beyond_loop(test, q))
                {
                    return Some(PassHeading::Neither);
                }
            }
            // A while header was tested before the body got a
            // chance to change the tested value. Keep both tests
            // when the operand is demonstrably still current.
            if let Cue::Comparison { condition: Some((operand, _, _)), .. } = previous {
                if self.same_scalar(entered, split, &operand.id) {
                    return None;
                }
            }
            let &[other, also] = self.next.get(&prior)?.as_slice() else {
                return None;
            };
            let out = if other == entered {
                also
            } else if also == entered {
                other
            } else {
                return None;
            };
            if headers.contains(&earlier)
                && self.real_edge(prior, entered)
                && self.real_edge(prior, out)
                && self.beyond_loop(prior, out)
                && !self.beyond_loop(prior, entered)
                && self.setup_dominates(entered, split)
            {
                return Some(PassHeading::Where);
            }
            return None;
        }
        // An earlier branch (including a previous loop's break)
        // governs entry to this loop. It is not tested again between
        // iterations. Check the current header and pass independently
        // of that earlier choice.
        let previous_loop = loops
            .iter()
            .any(|(s, _)| s.contains(earlier) && s.hi() <= scope.lo());
        let entry_test = !earlier.is_dummy()
            && !earlier.from_expansion()
            && earlier.hi() <= scope.lo()
            && matches!(previous, Cue::Comparison { .. } | Cue::Boolean { .. });
        if !(previous_loop || entry_test) || !self.beyond_loop(prior, entered)
        {
            return None;
        }
        let mut wild = Wildcards::default();
        let owner = self.mir.source.def_id().as_local()?;
        wild.visit_expr(self.tcx.hir_body_owned_by(owner).value);
        if !wild.1.contains(&scope) {
            return None;
        }
        let head = self
            .mir
            .basic_blocks
            .iter_enumerated()
            .find_map(|(bb, data)| {
                let term = data.terminator();
                (matches!(term.kind, TerminatorKind::FalseUnwind { .. })
                    && term.source_info.span.source_equal(scope)
                    && self.setup_dominates(bb.start_location(), split)
                    && self.repeats_test(split, bb.start_location())
                    && self.forces_test(bb, split.block))
                .then_some(bb)
            })?;
        if !self.prev.get(&head.start_location())?.iter().any(|&p| {
            self.real_edge(p, head.start_location())
                && self.mir.basic_blocks.dominators().dominates(head, p.block)
        }) {
            return None;
        }
        let point = self.mir.source_info(at).span.source_callsite();
        if !point.is_dummy() && point.lo() >= scope.hi() {
            let &[other, also] = self.next.get(&split)?.as_slice() else {
                return None;
            };
            let repeat = if other == leg {
                also
            } else if also == leg {
                other
            } else {
                return None;
            };
            let dom = self.mir.basic_blocks.dominators();
            if self.beyond_loop(split, leg)
                && self.real_edge(split, repeat)
                && self.forces_test(repeat.block, split.block)
                && wild.4.iter().any(|&(id, br)| {
                    let rustc_hir::Node::Expr(target) = self.tcx.hir_node(id) else {
                        return false;
                    };
                    target.span.source_equal(scope)
                        && self.reachable.iter().any(|&q| {
                            let s = self.mir.source_info(q).span;
                            !s.is_dummy()
                                && br.contains(s)
                                && leg.dominates(q, dom)
                                && q.dominates(at, dom)
                                && self.assignment(q).is_some()
                        })
                })
            {
                return Some(PassHeading::After);
            }
        }
        Some(PassHeading::Where)
    }

    // The full prefix includes earlier completed iterations. Three
    // or more Next results cannot be named as "both". Give the
    // exact last loop instead, but only where its freshly yielded
    // item (or exhaustion) suffices for this occurrence.
    fn iterator_heading(
        &self, p: &Proven, edge: Edge, loops: &[(Span, bool)], rows: &marks::Rows,
    ) -> Option<PassHeading> {
        use crate::row_space::RowOf;
        let Some(Cue::All(terms)) = p.cue.as_ref() else { return None };
        let ((from, to, label), prior) = terms.split_last()?;
        let Cue::Enum { choice:Choice::Next(v), .. } = label else { return None };
        if prior.len() < 2 || p.contrast.is_some() || p.both.is_some()
            || !prior.iter().all(|(_,_,q)| matches!(q,Cue::Enum {
                choice:Choice::Next(v), .. } if v=="None"))
            || *from != format!("{:?}",edge.0) || *to != format!("{:?}",edge.1)
        {
            return None;
        }
        let item = match v.as_str() {
            "None" => false,
            "Some" => true,
            _ => return None,
        };
        let at = self.selected_operation(p,edge)?;
        if !self.setup_dominates(edge.1,at) || !self.forces_test(edge.1.block,at.block) {
            return None;
        }
        let call = self.checked_next(edge, item)?;
        let span = self.mir.source_info(call).span.source_callsite();
        let test = self.mir.source_info(edge.0).span;
        if span.is_dummy() || !test.is_desugaring(rustc_span::DesugaringKind::ForLoop)
            || !span.source_equal(test.source_callsite())
        {
            return None;
        }
        let line = self.tcx.row_of(span);
        let mut at_line = loops.iter().filter(|(s,_)| self.tcx.row_of(*s)==line);
        if !span.source_equal(at_line.next()?.0) || at_line.next().is_some() {
            return None;
        }
        Some(PassHeading::Iterator{ row:rows.get(&line.0)?.0, item })
    }

    pub(super) fn continuations(&self, proofs:&mut [Proven], nodes:&[roxmltree::Node<'_, '_>], rows:&marks::Rows){
        use crate::row_space::RowOf;
        let mut alternatives=BTreeMap::new();
        let (headers,loops)=self.loop_headers();
        let mut endings = BTreeMap::new();
        self.settled_questions(proofs, nodes, rows);
        self.settled_loops(proofs, &loops, rows);
        for p in proofs {
            let Some((split,leg))=self.shown_edge(p) else{continue};
            let cue = p.shown_cue();
            let pass = match &cue {
                Some(Cue::ForPass { test, arrival, item: true, .. }) => Some((*test, *arrival)),
                Some(Cue::Enum { choice: Choice::Next(item), .. }) if item == "Some" => Some((split, leg)),
                _ => None,
            };
            if let Some(into) = pass.and_then(|edge| self.single_item_iteration(edge)) {
                p.execution.terminal_pass = true;
                p.evidence.push_str(&format!(" | iterator from {into:?} yields at most one item"));
            }
            // Keep the two choices in the proof. Only the actual final
            // test edge can rule out another pass through this test.
            if matches!(&cue, Some(Cue::All(terms)) if matches!(terms.as_slice(),
                [(_, _, Cue::Enum { choice: Choice::Next(item), .. }),
                 (from, to, Cue::Comparison { written: Some(_), .. })]
                     if item == "Some" && *from == format!("{split:?}") && *to == format!("{leg:?}")))
                && self.real_edge(split, leg) && self.beyond_loop(split, leg)
            {
                p.execution.terminal_pass = true;
                p.evidence.push_str(&format!(" | no real path from {leg:?} back to {split:?}"));
            }
            if let Some(heading)=self.pass_heading(p,(split,leg),&headers,&loops)
                .or_else(||self.iterator_heading(p,(split,leg),&loops,rows)) {
                p.execution.pass_heading=Some(heading);
                let (a,b) = templates::render(p);
                if matches!(heading,PassHeading::Iterator{..} | PassHeading::Neither)
                    && [a,b].iter().any(|s|s.split_whitespace().count()>25) {
                    p.execution.pass_heading=None;
                } else {
                    p.evidence.push_str(match heading {
                        PassHeading::Iterator{..} => "; numbered loop identified by its last next() test",
                        PassHeading::Neither => "; both tests read the unchanged value at pass entry",
                        _ => "; single test on every pass, preceding loop tests retained in proof",
                    });
                }
            }
            if loops.len() > 1 {
                // Only the stand-alone pass heading can leave a
                // disjoint iterator unnamed. Keep conjunctions (e.g.
                // both iterators finished) and explicit exit paths.
                let at = match (&p.cue,&p.domain.witness) {
                    (Some(Cue::ForPass { item:false, .. }), MarkWitness::Point(cut)) => Some(cut.at()),
                    (Some(Cue::ForPass { item:false, .. }), MarkWitness::Edge(point, _)) => Some(*point),
                    _ => None,
                };
                p.execution.exhausted_loop = *endings.entry((split,leg,at)).or_insert_with(||
                    self.loop_exhaustion((split,leg), &loops, rows, at));
            }
            let variant=matches!(cue,Some(Cue::Enum{choice:Choice::Variant(_),..}));
            // A previous iterator's exhaustion can precede every
            // visit to a different while-let. Check the current
            // pattern and a back edge independently of the prefix.
            if let Some(Cue::All(parts)) = &cue {
                if matches!(parts.as_slice(), [(_, _, Cue::Enum{choice:Choice::Next(end),..}),
                        (test, taken, last @ Cue::Enum{choice:Choice::Variant(_),..})]
                    if end == "None"
                    && *test == format!("{split:?}") && *taken == format!("{leg:?}")
                    && headers.contains(&self.mir.source_info(split).span)
                    && self.single_cue(split,leg).as_ref() == Some(last))
                    && self.repeats_test(split,leg) && self.while_path(p,split,leg)
                {
                    p.execution.while_pass = true;
                    p.evidence.push_str("; earlier iterator exhausted, current while pattern has a back edge and the chosen leg forces this operation");
                    continue
                }
            }
            let header=(variant || matches!(cue,Some(Cue::Boolean{..}|Cue::Comparison{..}))) &&
                headers.contains(&self.mir.source_info(split).span);
            if header && self.while_path(p,split,leg){
                p.execution.while_pass=true;
                p.evidence.push_str("; unique normal path from while body entry");
                continue
            }
            if (header || variant && matches!(p.fact,Fact::StorageEnd{..})) && self.loop_scope_exit(p,split,leg){
                p.execution.continuation=true;
                p.evidence.push_str("; loop exit, unique scope event dominating every normal return");
                continue
            }
            // The discriminant belongs to a while-let pattern, not a
            // match arm. The other live leg must revisit this test.
            // Retain the tested variant since a break can leave the
            // same loop on a different path.
            if header && variant && p.contrast.is_none() && p.departure.is_none()
                && p.approach.is_none() && self.real_edge(split,leg)
                && !self.invalid_choice(leg) && self.beyond_loop(split,leg)
                && self.next[&split].iter().any(|&other| other!=leg &&
                    self.real_edge(split,other) && !self.invalid_choice(other)
                    && !self.mir[other.block].is_cleanup && self.repeats_test(split,other))
            {
                p.execution.while_exit=true;
                p.evidence.push_str("; while pattern exit, alternate leg repeats the test");
                if let Some((take,jump,end,join)) = self.empty_break(p,split,leg) {
                    p.execution.empty_break = true;
                    p.evidence.push_str(&format!(
                        "; sole payload moved at {take:?}, break at {jump:?} retires empty slot at {end:?}, both exits reach {join:?}"
                    ));
                }
                continue
            }
            let loop_exit=matches!(&cue,Some(Cue::Enum{choice:Choice::Next(v),..}) if v=="None");
            let success=matches!(&cue,Some(Cue::Enum{choice:Choice::Continue,..}));
            // With an earlier loop left out, a bare "the loop" needs its line.
            if loop_exit && !p.execution.settled.is_empty() {
                p.execution.exhausted_loop=self.checked_next((split,leg),false).and_then(|call|
                    rows.get(&self.tcx.row_of(self.mir.source_info(call).span.source_callsite()).0))
                    .map(|&(line,_)|NestedLoop::Line(line));
            }
            if !loop_exit && !success || p.contrast.is_some() || p.departure.is_some(){continue}
            let at=match p.domain.witness{
                MarkWitness::Point(c)=>origin(c),
                MarkWitness::Edge(a,_)=>a,
                _=>continue,
            };
            if !self.real_edge(split,leg){continue}
            let (seen,lines,exits)=alternatives.entry((split,leg)).or_insert_with(||{
                let mut seen=BTreeSet::new();
                let mut rows=BTreeSet::new();
                let mut exits=false;
                let mut work=self.next[&split].iter().copied()
                    .filter(|&n|n!=leg && self.real_edge(split,n) && !self.invalid_choice(n)).collect::<Vec<_>>();
                while let Some(q)=work.pop(){
                    if q==split || !seen.insert(q){continue}
                    if matches!(self.term(q),Some(TerminatorKind::Return)){exits=true}
                    if self.assignment(q).is_some() || matches!(self.term(q),
                        Some(TerminatorKind::Drop{..}|TerminatorKind::Call{..})){
                        let span=self.mir.source_info(q).span.source_callsite();
                        if !span.is_dummy(){rows.insert(self.tcx.row_of(span).0);}
                    }
                    work.extend(self.next.get(&q).into_iter().flatten().copied()
                        .filter(|&n|self.real_edge(q,n) && !self.invalid_choice(n)));
                }
                (seen,rows,exits)
            });
            if seen.is_empty() || seen.contains(&leg) || seen.contains(&at){continue}
            let point=self.mir.source_info(at).span.source_callsite();
            if point.is_dummy(){continue}
            p.execution.exhaustion_only=loop_exit && !*exits;
            if p.execution.exhaustion_only { p.execution.exhausted_loop=None; }
            let suffix=match &p.fact{
                Fact::CallerBoundary{..}=>false,
                // An iterator's own loan crosses the test. Only a
                // separate borrow issued on the continuing suffix
                // can lose the heading on its *end*.
                Fact::End{loan,secondary:None,link:None,..}=>loan.index.and_then(|i|
                    self.bwf.borrow_set.location_map().get_index(i)).is_some_and(|(&start,_)|{
                        let issue=self.mir.source_info(start).span.source_callsite();
                        self.branch(start)==Some((split,leg)) && !seen.contains(&start) &&
                            self.at_issue(start).as_ref()==Some(loan) &&
                            !issue.is_dummy() && issue.source_equal(point) &&
                            self.mir.source_info(split).span.source_callsite().hi()<=issue.lo()
                    }),
                Fact::End{..}=>false,
                _=>true
            };
            if p.execution.exhaustion_only && suffix{
                let test=self.mir.source_info(split).span.source_callsite();
                p.execution.continuation=!test.is_dummy() && test.hi()<=point.lo() &&
                    !lines.contains(&self.tcx.row_of(point).0);
            }
            // An end at a later expression on the normal suffix
            // (e.g. reading the extracted reference) is unambiguous.
            // Scope and drop sites at a shared brace are different.
            if success && *exits && self.branch(at)==Some((split,leg)) &&
                matches!(p.fact, Fact::End{..}|Fact::CallerBoundary{..}) &&
                self.assignment(at).is_some() && !self.mir.source_info(at).span.from_expansion() &&
                !lines.contains(&self.tcx.row_of(point).0) &&
                self.tcx.row_of(self.mir.source_info(split).span.source_callsite()).0<self.tcx.row_of(point).0{
                p.execution.continuation=true;
            }
            if success && *exits && !lines.contains(&self.tcx.row_of(point).0) &&
                !matches!(p.fact,Fact::StorageEnd{..}|Fact::End{..}|Fact::CallerBoundary{..}|Fact::Drop{..}){
                p.execution.continuation=true;
            }
        }
    }
}
