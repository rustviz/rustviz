//! Check a recurring move on the graph of MIR consumers. Each
//! consumer has already been matched to its operand and point by
//! Machine and Census. Before an edge can be used in the backwards
//! search it must be reachable without an earlier failing use.
use super::*;
use crate::steps::loops::{Arrival as When, Demand as Need, Failure, Leg};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Node {
    leaf: usize,
    index: usize,
    edit: bool,
    empty: bool,
}

enum Effect {
    Read(Need, bool),
    Define,
    None,
}

impl Node {
    fn effect(self, h: &History, slot: Slot) -> Effect {
        if self.edit {
            return Effect::Read(Need::Edit, true);
        }
        let Some(e) = h.events.get(self.index) else {
            return Effect::None;
        };
        match &e.action {
            Enter { slot: s } | Empty { slot: s } if *s == slot => Effect::Define,
            Write { target, .. } if target.slot == slot => Effect::Define,
            Read { source, mode, .. } if source.slot == slot => {
                Effect::Read(Need::Written(source.token.start), *mode == Mode::Move)
            }
            Borrow { source, .. }
            | Load { source, .. }
            | Store { target: source, .. }
            | DropThrough { target: source, .. }
                if source.slot == slot =>
            {
                Effect::Read(Need::Written(source.token.start), false)
            }
            _ => Effect::None,
        }
    }
}

struct Graph<'a> {
    test: Option<crate::steps::Site>,
    words: Vec<&'a History>,
    next: Vec<Option<usize>>,
    trees: Vec<std::ops::Range<usize>>,
}

impl Graph<'_> {
    fn solve(&self, before: usize, slot: Slot) -> Check<BTreeSet<Failure>> {
        let create = |leaf: usize, index, empty| {
            let p = self.words[leaf].piece.as_ref().unwrap();
            let edit = p
                .cuts
                .iter()
                .any(|b| b.before == before && b.gap.cut == index);
            Node {
                leaf,
                index,
                empty,
                edit,
            }
        };
        let when = |leaf: usize| {
            if self.words[leaf].piece.as_ref().unwrap().back {
                When::Again
            } else {
                When::Entry
            }
        };
        let mut queue = VecDeque::new();
        let mut parents = BTreeMap::<Node, Vec<(Node, Option<Leg>)>>::new();
        for i in self.trees[0].clone() {
            let n = create(i, 0, false);
            parents.insert(n, vec![]);
            queue.push_back(n);
        }
        let mut failed = Vec::new();
        while let Some(n) = queue.pop_front() {
            let h = self.words[n.leaf];
            let p = h.piece.as_ref().ok_or(Error::Choices)?;
            let empty = match n.effect(h, slot) {
                Effect::Read(need, _) if n.empty => {
                    failed.push((n, need));
                    continue;
                }
                Effect::Read(_, moves) => moves,
                Effect::Define => false,
                Effect::None => n.empty,
            };
            let mut push = |child, leg| {
                let seen = parents.contains_key(&child);
                parents.entry(child).or_default().push((n, leg));
                if !seen {
                    queue.push_back(child)
                }
            };
            if n.edit {
                push(
                    Node {
                        edit: false,
                        empty,
                        ..n
                    },
                    None,
                );
            } else if n.index < h.events.len() {
                let leg = h
                    .turns
                    .first()
                    .filter(|t| self.test == Some(t.fork.test) && t.start == n.index + 1)
                    .map(|t| if t.arm == 0 { Leg::Enter } else { Leg::Leave });
                push(create(n.leaf, n.index + 1, empty), leg);
            } else if let Some(to) = self.next[n.leaf] {
                let leg = if p.from.is_some() {
                    Leg::Back
                } else {
                    Leg::Entry
                };
                for i in self.trees[to].clone() {
                    push(create(i, self.words[i].first(), empty), Some(leg));
                }
            }
        }
        let mut result = BTreeSet::new();
        for (bad, needed) in failed {
            let mut search = VecDeque::from([(bad, Vec::new())]);
            let mut visited = BTreeSet::new();
            while let Some((to, trail)) = search.pop_front() {
                if !visited.insert(to) {
                    continue;
                }
                for &(from, label) in &parents[&to] {
                    let mut route = trail.clone();
                    if matches!(label, Some(Leg::Entry | Leg::Back)) {
                        // A constant test has no paid operation between
                        // the incoming edge and the selected arm.
                        let row = self.words[to.leaf];
                        if let Some(t) = row
                            .turns
                            .first()
                            .filter(|t| self.test == Some(t.fork.test) && t.start == row.first())
                        {
                            route.push(if t.arm == 0 { Leg::Enter } else { Leg::Leave });
                        }
                    }
                    route.extend(label);
                    match from.effect(self.words[from.leaf], slot) {
                        Effect::Read(lost, true) if !from.empty => {
                            route.reverse();
                            result.insert(Failure {
                                lost,
                                on: when(from.leaf),
                                route,
                                needed,
                                when: when(bad.leaf),
                            });
                        }
                        Effect::None if from.empty && label.is_none() => {
                            search.push_front((from, route))
                        }
                        Effect::None if from.empty => search.push_back((from, route)),
                        _ => return Err(Error::Ownership),
                    }
                }
            }
        }
        Ok(crate::steps::loops::witnesses(result))
    }
}

// Insert one store on G. Until the local dies, reaching a real
// store or the same proposed store would install it a second time.
// The point can be on just one incoming edge to a join.
fn second_store(body: &Body<'_>, local: Local, at: control::Cut) -> bool {
    use control::Cut;
    let start = match at {
        Cut::Before { block, statement } => mir::Location {
            block: BasicBlock::from_usize(block),
            statement_index: statement,
        },
        Cut::Edge { to, .. } => BasicBlock::from_usize(to).start_location(),
    };
    let mut todo = vec![start];
    let mut visited = BTreeSet::new();
    while let Some(loc) = todo.pop() {
        if !visited.insert(loc) {
            continue;
        }
        let bb = &body[loc.block];
        if let Some(stmt) = bb.statements.get(loc.statement_index) {
            match &stmt.kind {
                S::StorageLive(x) | S::StorageDead(x) if *x == local => continue,
                S::Assign(pair) if pair.0.as_local() == Some(local) => return true,
                _ => (),
            }
            let next = loc.successor_within_block();
            if Cut::before(next) == at {
                return true;
            }
            todo.push(next);
        } else {
            let term = bb.terminator();
            if matches!(term.kind, T::Call{destination,..} if destination.as_local() == Some(local))
            {
                return true;
            }
            for (ordinal, succ) in term
                .successors()
                .enumerate()
                .filter(|&(_, s)| !body[s].is_cleanup)
            {
                let next = succ.start_location();
                let edge = Cut::Edge {
                    from: loc.block.index(),
                    to: succ.index(),
                    case: matches!(&term.kind,T::SwitchInt{targets,..} if targets.all_targets().iter().filter(|&&t|t==succ).count()>1).then_some(ordinal),
                };
                if edge == at || Cut::before(next) == at {
                    return true;
                }
                todo.push(next);
            }
        }
    }
    false
}

pub(super) fn check(
    body: &Body<'_>,
    program: &lowered::Program,
    proofs: &mut Paths<Proof>,
) -> Check<()> {
    let mut graph = Graph {
        test: program.iteration.as_ref().and_then(|p| p.syntax.test),
        words: Vec::new(),
        next: Vec::new(),
        trees: Vec::new(),
    };
    for (paths, edges) in proofs.entries() {
        let start = graph.words.len();
        graph
            .words
            .extend(paths.iter().map(|path| &path.value.observed));
        graph.trees.push(start..graph.words.len());
        graph.next.extend_from_slice(edges);
    }
    let mut answers = BTreeMap::new();
    for h in &graph.words {
        for b in &h.piece.as_ref().ok_or(Error::Choices)?.cuts {
            for (&slot, answer) in b.gap.active.iter().zip(&b.gap.slots) {
                if answer.take.is_some() && answer.hidden_by.is_none() {
                    if let std::collections::btree_map::Entry::Vacant(k) =
                        answers.entry((b.before, slot))
                    {
                        k.insert(graph.solve(b.before, slot)?);
                    }
                }
            }
        }
    }
    for proof in proofs.values_mut() {
        let h = &mut proof.observed;
        let p = h.piece.as_mut().ok_or(Error::Choices)?;
        for (b, &at) in p.cuts.iter_mut().zip(&proof.boundaries) {
            for (&slot, a) in b.gap.active.iter().zip(&mut b.gap.slots) {
                let root = &program.roots[slot];
                if a.assign
                    && !root.mutable
                    && second_store(body, Local::from_usize(root.local), at)
                {
                    a.assign = false;
                }
                let Some(failed) = answers.get(&(b.before, slot)) else {
                    continue;
                };
                if !failed.is_empty() {
                    a.take = Some(false);
                    b.failures.insert(slot, failed.iter().cloned().collect());
                }
            }
        }
        for gap in &mut h.gaps {
            let b = p
                .cuts
                .iter()
                .find(|b| b.gap.first <= gap.first && gap.last <= b.gap.last)
                .ok_or(Error::Scope)?;
            for (a, v) in gap.slots.iter_mut().zip(&b.gap.slots) {
                a.take = v.take;
                a.assign = v.assign;
            }
        }
    }
    Ok(())
}
