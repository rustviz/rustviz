//! Which edges a question ranges over is part of its type. In particular
//! never answer a loan or restriction question on a projected runtime body.
use rustc_middle::mir::{BasicBlock, Body, START_BLOCK, StatementKind, TerminatorKind};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum View {
    /// The unchanged graph rustc checks, including fake reads, imaginary
    /// successors, unwind cleanup, and returns from opaque calls.
    BorrowCheck,
    /// Normal row scheduling including imaginary continuations.
    CheckedNormal,
    /// Drop elaboration and runtime initialization need real unwind edges.
    RuntimeWithUnwind,
    /// Normal execution before selection of displayable paths.
    RuntimeNormal,
}

/// Iterate the unprojected borrow-check graph without allocating.
/// Keep the compiler's successor order, including duplicate edges.
pub(crate) fn borrow_edges<'a, 'tcx: 'a>(
    term: &'a rustc_middle::mir::Terminator<'tcx>,
) -> impl Iterator<Item = BasicBlock> + 'a {
    crate::work::work(crate::work::Work::Graph, 1);
    term.successors()
}

/// Inverse of borrow_edges, including imaginary predecessors.
/// rustc caches this index, preserving duplicate edges and order.
pub(crate) fn borrow_predecessors<'a>(
    body: &'a Body<'_>,
    block: BasicBlock,
) -> &'a [BasicBlock] {
    crate::work::work(crate::work::Work::Graph, 1);
    &body.basic_blocks.predecessors()[block]
}

impl View {
    pub fn successors(self, body: &Body<'_>, bb: BasicBlock) -> Vec<BasicBlock> {
        crate::work::work(crate::work::Work::Graph, 1);
        let t = body[bb].terminator();
        if matches!(self, Self::RuntimeNormal | Self::RuntimeWithUnwind) {
            if let TerminatorKind::FalseEdge { real_target, .. }
            | TerminatorKind::FalseUnwind { real_target, .. } = t.kind
            {
                return if self == Self::RuntimeNormal && body[real_target].is_cleanup {
                    vec![]
                } else {
                    vec![real_target]
                };
            }
        }
        borrow_edges(t)
            .filter(|&z| {
                matches!(self, Self::BorrowCheck | Self::RuntimeWithUnwind) || !body[z].is_cleanup
            })
            .collect()
    }

    /// Display projection only. FakeRead can be quiet in a picture but
    /// keeps a borrow live and must survive in the borrow-check graph.
    pub fn visible(self, body: &Body<'_>) -> BTreeSet<BasicBlock> {
        assert!(self != Self::BorrowCheck);
        let mut reached = BTreeSet::new();
        let mut todo = vec![START_BLOCK];
        while let Some(bb) = todo.pop() {
            if !is_unreachable(body, bb) && reached.insert(bb) {
                todo.extend(self.successors(body, bb));
            }
        }
        reached
    }
}

/// Runtime row traversal excludes compiler bookkeeping ending in
/// Unreachable. Proven non-returning local calls are a separate exit cut.
pub(crate) fn executable(body: &Body<'_>, bb: BasicBlock) -> Vec<BasicBlock> {
    View::RuntimeNormal
        .successors(body, bb)
        .into_iter()
        .filter(|&z| !is_unreachable(body, z))
        .collect()
}
/// Whether `to` is among `executable(body, from)`, without listing them: a
/// `match` on a character can have a thousand.
pub(crate) fn executes(body: &Body<'_>, from: BasicBlock, to: BasicBlock) -> bool {
    crate::work::work(crate::work::Work::Graph, 1);
    let t = body[from].terminator();
    let edge = match t.kind {
        TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => real_target == to,
        _ => borrow_edges(t).any(|z| z == to),
    };
    edge && !body[to].is_cleanup && !is_unreachable(body, to)
}

/// A block from which every path ends in MIR's `unreachable` (the
/// fall-through of a slice pattern's length test, a match's impossible
/// `otherwise`), with nothing on the way but bookkeeping: no path runs it.
pub fn is_unreachable(body: &Body<'_>, bb: BasicBlock) -> bool {
    fn dead(body: &Body<'_>, bb: BasicBlock, depth: usize) -> bool {
        let data = &body.basic_blocks[bb];
        let quiet = data.statements.iter().all(|s| {
            matches!(
                s.kind,
                StatementKind::StorageDead(_)
                    | StatementKind::StorageLive(_)
                    | StatementKind::Nop
                    | StatementKind::FakeRead(..)
                    | StatementKind::PlaceMention(..)
            )
        });
        if !quiet || depth > 8 {
            return false;
        }
        match &data.terminator().kind {
            TerminatorKind::Unreachable => true,
            TerminatorKind::Goto { target } => dead(body, *target, depth + 1),
            TerminatorKind::FalseEdge { real_target, .. } => dead(body, *real_target, depth + 1),
            _ => false,
        }
    }
    dead(body, bb, 0)
}

/// Cached inverse of all edges on the supplied body. For borrow-check
/// questions this must be the original MIR. Layout can also query the
/// already-projected runtime body (with imaginary edges removed).
pub(crate) fn incoming<'a>(body: &'a Body<'_>, bb: BasicBlock) -> &'a [BasicBlock] {
    crate::work::work(crate::work::Work::Graph, 1);
    &body.basic_blocks.predecessors()[bb]
}

/// The blocks from which the function still returns, on a way that doesn't
/// unwind.
pub(crate) fn returning(body: &Body<'_>) -> BTreeSet<BasicBlock> {
    let mut found = BTreeSet::new();
    let mut todo: Vec<BasicBlock> = body.basic_blocks.iter_enumerated()
        .filter(|(_, d)| matches!(d.terminator().kind, TerminatorKind::Return)).map(|(b, _)| b).collect();
    while let Some(b) = todo.pop() {
        if !body[b].is_cleanup && found.insert(b) { todo.extend(incoming(body, b)); }
    }
    found
}

/// Borrow the cache across a walk. This does not build another CFG.
pub(crate) struct Inputs<'a, 'tcx>(pub &'a Body<'tcx>);
impl std::ops::Index<BasicBlock> for Inputs<'_, '_> {
    type Output = [BasicBlock];
    fn index(&self, bb: BasicBlock) -> &Self::Output {
        incoming(self.0, bb)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn graph_walks_choose_a_view() {
        // The independent checker and fact_map deliberately use raw
        // compiler APIs. Product code and layout must declare the view.
        fn check(dir: &Path) {
            for entry in dir.read_dir().unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    if !path.ends_with("tests") {
                        check(&path);
                    }
                } else if path.extension().is_some_and(|s| s == "rs")
                    && !path.ends_with("facts/graph.rs")
                {
                    let content = std::fs::read_to_string(&path).unwrap();
                    let compact: String = content.split_whitespace().collect();
                    for needle in [".successors()", ".predecessors()"] {
                        assert!(
                            !compact.contains(needle),
                            "choose a graph view for {needle} in {}",
                            path.display()
                        );
                    }
                }
            }
        }
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for dir in ["facts", "svg_generator"] {
            check(&src.join(dir));
        }
    }
}
