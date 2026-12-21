//! A test inside a repeating loop can select a single visit. The
//! operation itself must be repeatable for a per-pass heading.
use super::*;

impl Compiler<'_, '_> {
    // Work backwards to find the part of this loop that can return
    // to its header. Every ordinary edge leaving that part must force
    // the selected operation. In particular, a return on another edge
    // or a second loop that could avoid the operation defeats this.
    fn common_continuation(&self, header: Location, at: Location) -> bool {
        let span = self.mir.source_info(at).span.source_callsite();
        let scope = self.mir[header.block]
            .terminator()
            .source_info
            .span
            .source_callsite();
        if span.is_dummy()
            || scope.is_dummy()
            || span.lo() < scope.hi()
            || !self.beyond_loop(header, at)
        {
            return false;
        }
        let dom = self.mir.basic_blocks.dominators();
        let mut body = BTreeSet::new();
        let mut work = vec![header];
        while let Some(q) = work.pop() {
            if !body.insert(q) {
                continue;
            }
            work.extend(
                self.prev
                    .get(&q)
                    .into_iter()
                    .flatten()
                    .copied()
                    .filter(|&from| {
                        self.real_edge(from, q)
                            && !self.mir[from.block].is_cleanup
                            && dom.dominates(header.block, from.block)
                    }),
            );
        }
        let mut found = false;
        for &q in &body {
            for &to in self.next.get(&q).into_iter().flatten() {
                if body.contains(&to) || self.mir[to.block].is_cleanup || !self.real_edge(q, to) {
                    continue;
                }
                if !self.forces_test(to.block, at.block) {
                    return false;
                }
                found = true;
            }
        }
        found
    }

    pub(in super::super) fn final_visits(&self, proofs: &mut [Proven]) {
        let mut cyclic = BTreeMap::new();
        for p in proofs {
            let next =
                |c: &Cue| matches!(c, Cue::Enum{choice:Choice::Next(item),..} if item=="Some");
            let candidate = match p.cue.as_ref() {
                Some(
                    Cue::LoopPass { .. } | Cue::ForPass { item: true, .. } | Cue::PassExits { .. },
                ) => true,
                Some(Cue::All(terms)) => {
                    terms.iter().any(|(_, _, c)| next(c))
                        || matches!(
                            p.execution.pass_heading,
                            Some(PassHeading::Where | PassHeading::Neither)
                        )
                }
                Some(c) => next(c),
                None => false,
            };
            if !candidate {
                continue;
            }
            let (from, to) = match p.domain.witness {
                MarkWitness::Point(cut) => (origin(cut), None),
                MarkWitness::Edge(a, b) if self.real_edge(a, b) => (a, Some(b)),
                _ => continue,
            };
            if !self.reachable.contains(&from) || self.mir[from.block].is_cleanup {
                continue;
            }
            // A point is repeatable iff its block lies on a cycle.
            // For an edge also require a way back from its own target.
            let repeats = *cyclic.entry((from.block, to)).or_insert_with(|| {
                let start = from.block.start_location();
                if let Some(target) = to {
                    self.repeats_test(start, target)
                } else {
                    self.next
                        .get(&start)
                        .into_iter()
                        .flatten()
                        .any(|&q| self.real_edge(start, q) && self.repeats_test(start, q))
                }
            });
            if repeats {
                continue;
            }
            let after = matches!(p.cue, Some(Cue::LoopPass{header,..}) if self.common_continuation(header, from));
            p.execution.pass_end = Some(if after { PassEnd::After } else { PassEnd::Last });
            p.evidence
                .push_str(&format!("; no repeat of {from:?} via {to:?}"));
            if after {
                p.evidence
                    .push_str(", all normal loop exits reach this point");
            }
        }
    }
}
