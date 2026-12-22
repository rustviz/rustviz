//! A test that a line is behind on every path is no news to its reader.
//! The complete chain stays in the certificate. Only its text is shorter,
//! and only after proving that the line has no other way in.
use super::*;

impl Compiler<'_, '_> {
    // Everything the other outcomes of this test can still reach, and
    // the source rows on which they do something. Neither repeats the test.
    fn elsewhere(&self, (split, leg): Edge) -> (BTreeSet<Location>, BTreeSet<crate::row_space::ModelRow>) {
        use crate::row_space::RowOf;
        let mut seen = BTreeSet::new();
        let mut rows = BTreeSet::new();
        let mut work: Vec<_> = self.next.get(&split).into_iter().flatten().copied()
            .filter(|&q| q != leg && self.real_edge(split, q) && !self.invalid_choice(q)).collect();
        while let Some(q) = work.pop() {
            if q == split || !seen.insert(q) { continue }
            if self.assignment(q).is_some() || matches!(self.term(q),
                Some(TerminatorKind::Drop { .. } | TerminatorKind::Call { .. } | TerminatorKind::Return))
            {
                let span = self.mir.source_info(q).span.source_callsite();
                if !span.is_dummy() { rows.insert(self.tcx.row_of(span)); }
            }
            work.extend(self.next.get(&q).into_iter().flatten().copied()
                .filter(|&to| self.real_edge(q, to) && !self.invalid_choice(to)));
        }
        (seen, rows)
    }

    // The MIR edges named by the terms of this proof's condition.
    fn chain(&self, p: &Proven) -> Option<Vec<Edge>> {
        let last = p.arm?;
        let Some(Cue::All(terms)) = &p.cue else { return Some(vec![last]) };
        let mut edges = self.prerequisites(last.0)?;
        edges.push(last);
        (edges.len() == terms.len() && edges.iter().zip(terms).all(|((a, b), (x, y, _))|
            *x == format!("{a:?}") && *y == format!("{b:?}"))).then_some(edges)
    }

    /// The last test the text still tells.
    pub(super) fn shown_edge(&self, p: &Proven) -> Option<Edge> {
        if p.execution.settled.is_empty() { return p.arm }
        self.chain(p)?.into_iter().enumerate()
            .filter(|(i, _)| !p.execution.settled.contains(i)).next_back().map(|(_, e)| e)
    }

    /// "?" without a line means the one on the reader's own line. Leave
    /// out an earlier one that this line is behind anyway, and number any
    /// other. The end of a scope can share its brace with the early return:
    /// then both outcomes stay in its text.
    pub(super) fn settled_questions(&self, proofs: &mut [Proven],
        nodes: &[roxmltree::Node<'_, '_>], rows: &marks::Rows) {
        use crate::row_space::RowOf;
        let mut others = BTreeMap::new();
        for p in proofs {
            let question = |c: &Cue| matches!(c, Cue::Enum { choice: Choice::Continue | Choice::Residual, .. });
            let index = match &p.cue {
                Some(c) if question(c) => 0,
                // Two of them are counted, not called "?".
                Some(Cue::All(terms)) if terms.iter().filter(|t| question(&t.2)).count() == 1 =>
                    terms.iter().position(|t| question(&t.2)).unwrap(),
                _ => continue,
            };
            // "This reborrow is the last direct use of parameter b": a Book
            // figure (x15_question_in_main_style) has this sentence, and its
            // text waits for the coordinator's word.
            if p.last_read.is_some()
                && matches!(p.fact, Fact::CallerBoundary { boundary: Boundary::Reborrow { .. }, .. }) { continue }
            if p.contrast.is_some() { continue }
            let scope_end = matches!(p.fact, Fact::StorageEnd { .. } | Fact::NoPayload { .. } | Fact::Drop { .. });
            let Some(edge) = self.chain(p).map(|c| c[index]) else { continue };
            if !matches!(self.cue(edge.0, edge.1), Some(Cue::Enum { choice: Choice::Continue, .. })) {
                continue;
            }
            let at = match p.domain.witness {
                MarkWitness::Point(c) => origin(c),
                MarkWitness::Edge(a, _) => a,
                _ => continue,
            };
            let test = self.mir.source_info(edge.0).span;
            let here = self.mir.source_info(at).span.source_callsite();
            if test.is_dummy() || here.is_dummy() || !self.real_edge(edge.0, edge.1)
                || !test.is_desugaring(rustc_span::DesugaringKind::QuestionMark) {
                continue;
            }
            // The operator is the last character of its expression.
            let test = test.source_callsite();
            let asked = self.tcx.end_row_of(test);
            // A mark at an early exit is drawn on the line that leaves, not
            // on the brace where rustc puts the end of the scope.
            let row = nodes.get(p.node).and_then(|n| n.attribute("data-rv-line")?.parse::<usize>().ok())
                .and_then(|line| rows.iter().find(|(_, at)| at.0 == line))
                .map_or_else(|| self.tcx.row_of(here), |(&row, _)| crate::row_space::ModelRow(row));
            if asked == row { continue }
            let (seen, busy) = others.entry(edge).or_insert_with(|| self.elsewhere(edge));
            if !seen.is_empty() && !seen.contains(&edge.1) && !seen.contains(&at) && !busy.contains(&row)
                && asked < row && test.hi() <= here.lo()
                && self.mir.basic_blocks.dominators().dominates(edge.1.block, at.block)
            {
                p.evidence.push_str(&format!("; {at:?} is only behind the success {edge:?} of an earlier line"));
                if matches!(p.cue, Some(Cue::All(_))) {
                    p.execution.settled.push(index);
                } else {
                    p.execution.continuation = true;
                }
            } else if scope_end && busy.contains(&row) {
                // The early return ends its scopes on this brace too.
            } else if let Some(&(line, _)) = rows.get(&asked.0) {
                p.execution.question_line = Some(line);
            }
        }
    }

    /// A for loop that ran out before another one started says nothing
    /// about the later loop. Its None edge comes before every visit to the
    /// later next(), so the later loop is told like any other. A loop that
    /// can already be named by its line keeps that name.
    pub(super) fn settled_loops(&self, proofs: &mut [Proven], loops: &[(Span, bool)], rows: &marks::Rows) {
        for p in proofs {
            let Some(Cue::All(terms)) = &p.cue else { continue };
            let next = |i: usize| match &terms[i].2 {
                Cue::Enum { choice: Choice::Next(v), .. } => Some(v == "Some"),
                _ => None,
            };
            // Only a text of the later loop, or of its end, is about it. The
            // text never tells that an assertion held.
            let last = terms.iter().rposition(|t| !matches!(t.2, Cue::AssertSuccess { .. }));
            if (0..terms.len()).filter(|&i| next(i).is_some()).count() < 2
                || last.and_then(next).is_none()
                    && (0..terms.len()).rev().find_map(next) != Some(true) { continue }
            let (Some(edges), Some(arm)) = (self.chain(p), p.arm) else { continue };
            if self.iterator_heading(p, arm, loops, rows).is_some() { continue }
            let done: Vec<_> = (0..edges.len()).filter(|&i| next(i) == Some(false)
                && self.checked_next(edges[i], false).is_some()
                && (i + 1..edges.len()).any(|j| next(j).is_some()
                    && self.setup_dominates(edges[i].1, edges[j].0))).collect();
            if done.is_empty() { continue }
            p.evidence.push_str(&format!("; completed before the later loop: {:?}",
                done.iter().map(|&i| edges[i]).collect::<Vec<_>>()));
            p.execution.settled.extend(done);
        }
    }
}
