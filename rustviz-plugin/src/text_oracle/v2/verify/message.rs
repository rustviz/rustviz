//! A call written in an assertion message runs on a real branch.
//! The reporter's own operands are not the student's calls. Establish
//! the macro, the entire test, the selected edge and the particular
//! expression before reusing an existing target for a boundary.
use super::*;

fn one<T>(mut items: impl Iterator<Item = T>) -> Option<T> {
    let first = items.next()?;
    items.next().is_none().then_some(first)
}

impl Compiler<'_, '_> {
    fn message_path(&self, edge: (Location, Location)) -> Option<(rustc_span::Span, Location)> {
        let (test, entry) = edge;
        let other = one(self
            .next
            .get(&test)?
            .iter()
            .copied()
            .filter(|&t| t != entry))?;
        let Cue::AssertSuccess {
            mac: "assert",
            failure,
        } = self.passing_assertion(test, other)?
        else {
            return None;
        };
        let mut block = entry.block;
        let mut seen = BTreeSet::new();
        while seen.insert(block) && block != other.block && !self.mir[block].is_cleanup {
            let point = self.mir.terminator_loc(block);
            if matches!(
                self.term(point),
                Some(TerminatorKind::Call { target: None, .. })
            ) {
                let report = self.mir.source_info(point).span;
                let exp = report.macro_backtrace().find(|p| {
                    p.macro_def_id.is_some_and(|d| {
                        self.tcx
                            .is_diagnostic_item(rustc_span::Symbol::intern("assert_macro"), d)
                    })
                })?;
                return (failure == format!("{point:?}") && !exp.call_site.from_expansion())
                    .then_some((exp.call_site, point));
            }
            block = one(self
                .next
                .get(&point)?
                .iter()
                .filter(|&&q| self.real_edge(point, q) && !self.mir[q.block].is_cleanup))?
            .block;
        }
        None
    }

    pub(super) fn message_actions(&self, out: &mut [Proven], nodes: &[roxmltree::Node<'_, '_>]) {
        let mut changes = Vec::new();
        let mut reports = Vec::new();
        for (i, p) in out.iter().enumerate() {
            let Some(edge) = p.arm else { continue };
            if !matches!(p.cue(),Some(Cue::AssertFailure{mac}) if mac=="assert") {
                continue;
            }
            let Some((span, report)) = self.message_path(edge) else {
                continue;
            };
            let written = |at: Location| {
                let loc = self.mir.source_info(at).span;
                !loc.is_dummy()
                    && !loc.from_expansion()
                    && span.contains(loc)
                    && self.branch(at) == Some(edge)
                    && self.reachable.contains(&at)
                    && !self.mir[at.block].is_cleanup
            };
            let ready = |q: &Proven| {
                nodes
                    .get(q.node)
                    .is_some_and(|n| n.attribute("data-tooltip-text").is_some())
            };
            // Only a compiler-created formatting argument for the result
            // of a written call. The call and its argument loans survive.
            if let Fact::MacroInput {
                mac,
                purpose: MacroUse::Formatting,
                loan,
                source_call,
                ..
            } = p.fact()
            {
                let [call] = source_call.as_slice() else {
                    continue;
                };
                let Some(TerminatorKind::Call {
                    destination,
                    target: Some(_),
                    ..
                }) = self.term(*call)
                else {
                    continue;
                };
                let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
                    continue;
                };
                let same_report = self
                    .mir
                    .source_info(at)
                    .span
                    .macro_backtrace()
                    .any(|frame| {
                        frame.call_site == span
                            && frame.macro_def_id.is_some_and(|id| {
                                self.tcx.is_diagnostic_item(
                                    rustc_span::Symbol::intern("assert_macro"),
                                    id,
                                )
                            })
                    });
                if mac == "panic"
                    && same_report
                    && written(*call)
                    && destination.as_local().is_some()
                    && loan.source.id == PlaceId::new(self.tcx, *destination)
                    && !matches!(
                        self.mir.local_decls[destination.local].local_info(),
                        LocalInfo::User(_)
                    )
                    && self.straight(*call, at).is_some()
                    && self.straight(at, report).is_some()
                {
                    reports.push((i, *call, report))
                }
                continue;
            }
            if let Fact::Drop {
                place,
                temporary: true,
                ..
            } = p.fact()
            {
                let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
                    continue;
                };
                let Some(TerminatorKind::Drop { place: dst, .. }) = self.term(at) else {
                    continue;
                };
                let Some(l) = dst.as_local() else { continue };
                if place.id != PlaceId::local(l) || !ready(p) {
                    continue;
                }
                let Some(&[def]) = self.definitions.get(&l).map(Vec::as_slice) else {
                    continue;
                };
                if written(def)
                    && matches!(self.term(def),Some(TerminatorKind::Call{
                    destination,target:Some(_),..}) if destination==dst)
                    && def.dominates(at, self.mir.basic_blocks.dominators())
                    && self.branch(at) == Some(edge)
                    && self.straight(at, report).is_some()
                {
                    changes.push((i, p.node, at, report))
                }
                continue;
            }
            let Fact::End {
                loan,
                returning: Some(CallEnd::Named(_)),
                link: None,
                ..
            } = p.fact()
            else {
                continue;
            };
            let MarkWitness::Edge(at, to) = p.domain.witness else {
                continue;
            };
            if !written(at)
                || !self.real_edge(at, to)
                || !matches!(self.term(at),Some(TerminatorKind::Call{target:Some(t),..}) if *t==to.block)
                || loan.index.is_none()
            {
                continue;
            }
            let on_path = |q: &Proven| q.arm == Some(edge) && q.cue == p.cue;
            let Some(start) = one(out
                .iter()
                .filter_map(|q| {
                    let (Fact::Borrow { loan: a, .. } | Fact::Reserve { loan: a, .. }) = q.fact()
                    else {
                        return None;
                    };
                    let MarkWitness::Point(Cut::At(pos)) = q.domain.witness else {
                        return None;
                    };
                    (on_path(q)
                        && a == loan
                        && written(pos)
                        && pos.dominates(at, self.mir.basic_blocks.dominators()))
                    .then_some(pos)
                })
                .collect::<BTreeSet<_>>()
                .into_iter())
            else {
                continue;
            };
            let Some((_, Rvalue::Ref(_, _, src))) = self.assignment(start) else {
                continue;
            };
            if PlaceId::new(self.tcx, *src) != loan.source.id {
                continue;
            }
            let anchor = if ready(p) {
                Some(p.node)
            } else {
                one(out
                    .iter()
                    .filter(|q| ready(q))
                    .filter_map(|q| {
                        let present = match q.fact() {
                            Fact::Caption {
                                label: captions::Label::Function { .. },
                            } => q.domain.witness == MarkWitness::Point(Cut::Before(at)),
                            Fact::Result { .. } => {
                                q.domain.witness == MarkWitness::Edge(at, to) && on_path(q)
                            }
                            // The same call ends a reborrow of the reference
                            // created from this source. Require the real loan
                            // end, its receiving binding and exact dereference.
                            Fact::End { loan: parent, .. } => {
                                on_path(q)
                                    && q.domain.witness == p.domain.witness
                                    && parent
                                        .receiver
                                        .as_ref()
                                        .is_some_and(|r| r.id == PlaceId::local(src.local))
                                    && matches!(src.projection[..], [ProjectionElem::Deref])
                            }
                            _ => false,
                        };
                        present.then_some(q.node)
                    })
                    .collect::<BTreeSet<_>>()
                    .into_iter())
            };
            let Some(target) = anchor else { continue };
            changes.push((i, target, at, report));
            for (j, q) in out.iter().enumerate() {
                if !on_path(q) {
                    continue;
                }
                let paired = match q.fact() {
                    Fact::Borrow { loan: a, .. } | Fact::Reserve { loan: a, .. } => {
                        a == loan
                            && q.domain.witness == MarkWitness::Point(Cut::At(start))
                            && start.block == at.block
                    }
                    Fact::Activate {
                        loan: a,
                        site: ActivationSite::Call,
                        ..
                    } => a == loan && q.domain.witness == MarkWitness::Edge(at, to),
                    Fact::Result {
                        via: ResultPath::Whole,
                        ..
                    } => {
                        (q.node == target
                            || !ready(q) && nodes[target].attribute("data-rv-kind") == Some("fn"))
                            && q.domain.witness == MarkWitness::Edge(at, to)
                    }
                    _ => false,
                };
                if paired {
                    changes.push((j, if ready(q) { q.node } else { target }, at, report))
                }
            }
        }
        for (i, target, at, report) in changes {
            out[i].node = target;
            out[i].execution.message = Some((at, report));
            out[i].evidence.push_str(&format!(
                "; written assertion message at {at:?} before {report:?}"
            ));
        }
        for (i, call, report) in reports {
            out[i].execution.report_input = Some((call, report));
        }
    }
}
