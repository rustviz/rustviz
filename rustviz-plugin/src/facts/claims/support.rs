//! Partition operations. Never infer feasibility from syntactic guard
//! compatibility, nor transport a mixed existential into a strict subset.
use super::*;
use solver::{observations, replay, Row, NO, UNKNOWN, YES};
use std::collections::BTreeMap;
use Guard::*;

// A completed prefix can omit a later test without bypassing it. In
// Runtime, removing a mandatory block disconnects entry from every finished path.
// This structural test ignores constants, so is conservative.
fn mandatory(cfg: &Cfg, at: Location) -> bool {
    if !cfg.0.runtime {
        return false;
    }
    let mut pending = vec![rustc_middle::mir::START_BLOCK];
    let mut seen = BTreeSet::new();
    while let Some(bb) = pending.pop() {
        if bb == at.block || !seen.insert(bb) {
            continue;
        }
        let b = &cfg.0.blocks[bb.index()];
        if b.returns || b.diverges {
            return false;
        }
        pending.extend(b.exits.iter().map(|e| e.1));
    }
    true
}

impl Guard {
    fn decision(self) -> Option<(Epoch, Location)> {
        match self {
            Edge { epoch, at, .. } => Some((epoch, at)),
            LatchAgain { lp, visit, at, .. } | LatchExit { lp, visit, at, .. } => Some((Epoch::In(lp, visit), at)),
            _ => None,
        }
    }
    fn same_test(self, other: Self) -> bool {
        match (self, other) {
            (EnteredInitial(a) | EnteredBackedge(a), EnteredInitial(b) | EnteredBackedge(b)) => a == b,
            _ => self.decision().is_some() && self.decision() == other.decision(),
        }
    }
}
impl Default for Support {
    fn default() -> Self {
        Self::unresolved()
    }
}
impl Support {
    fn blank() -> Self {
        Self {
            origin: None,
            atoms: vec![],
            yes: BitSet::new(),
            no: BitSet::new(),
            maybe: BitSet::new(),
            unknown: BitSet::new(),
            budget: Budget::default(),
            invalid: 0,
            irreducible: 0,
            cutoffs: 0,
            nodes: 0,
            labels: 0,
        }
    }
    pub(super) fn unresolved() -> Self {
        Self::unknowns(1)
    }
    fn unknowns(n: usize) -> Self {
        let mut out = Self::blank();
        for id in 0..n.max(1) {
            out.push(id as u32, vec![], UNKNOWN)
        }
        out
    }
    pub(super) fn missing(d: &Domain) -> Self {
        Self::unknowns(observations(&d.witness).len())
    }
    pub(super) fn new(cfg: &Cfg, d: &Domain) -> Self {
        Self {
            origin: Some((cfg.clone(), d.clone())),
            ..Self::blank()
        }
    }
    pub(super) fn push(&mut self, obs: u32, guards: Vec<Guard>, mask: u8) {
        let i = self.atoms.len();
        self.atoms.push(Atom { obs, guards });
        match mask {
            YES => &mut self.yes,
            NO => &mut self.no,
            3 => &mut self.maybe,
            _ => &mut self.unknown,
        }
        .insert(i);
    }
    fn mask(&self, i: usize) -> u8 {
        if self.yes.contains(&i) {
            YES
        } else if self.no.contains(&i) {
            NO
        } else if self.maybe.contains(&i) {
            YES | NO
        } else {
            UNKNOWN
        }
    }
    /// Split on a complete test when possible, otherwise keep bypasses
    /// separate. Equal children need no test.
    pub(super) fn partition(&mut self, obs: u32, rows: &[Row]) {
        fn tree(rows: Vec<&Row>, depth: usize, cutoff: &mut bool, cfg: Option<&Cfg>) -> Vec<(Vec<Guard>, u8)> {
            let mask = rows.iter().fold(0, |b, r| b | r.mask);
            if mask.count_ones() > 1 && depth >= 128 {
                *cutoff = true;
                return vec![(vec![], UNKNOWN)];
            }
            if mask.count_ones() > 1 {
                // Prefer a common test. If the only distinction is a
                // bypassed decision, represent absence explicitly.
                for partial in [false, true] {
                    let mut tried = BTreeSet::new();
                    let candidates = rows.iter().take(if partial { rows.len() } else { 1 });
                    for &test in candidates.flat_map(|r| &r.guards) {
                        if !tried.insert(test) {
                            continue;
                        }
                        if partial && !matches!(test, Edge { .. }) {
                            continue;
                        }

                        let mut omitted = 0;
                        let mut groups = BTreeMap::<Guard, Vec<&Row>>::new();
                        for r in &rows {
                            let g = if let Some(&g) = r.guards.iter().find(|g| test.same_test(**g)) {
                                g
                            } else if let (true, Edge { at, epoch, .. }) = (partial && !r.open, test) {
                                Skipped { at, epoch }
                            } else if partial && r.open {
                                omitted |= r.mask;
                                continue;
                            } else {
                                groups.clear();
                                break;
                            };
                            groups.entry(g).or_default().push(*r);
                        }
                        if groups.len() < 2 {
                            continue;
                        }
                        // A completed answer with an unobserved suffix
                        // can overlap any outcome. Only split when every
                        // outcome and every possible bypass have witnesses.
                        if omitted != 0 {
                            let Edge {
                                epoch: Epoch::Outside,
                                at,
                                ..
                            } = test
                            else {
                                continue;
                            };
                            let Some(graph) = cfg else { continue };
                            if !groups.contains_key(&Skipped {
                                epoch: Epoch::Outside,
                                at,
                            }) && !mandatory(graph, at)
                                || !graph.successors(at).all(|(value, _)| {
                                    groups.contains_key(&Edge {
                                        epoch: Epoch::Outside,
                                        at,
                                        value,
                                    })
                                })
                            {
                                continue;
                            }
                        }
                        let mut children: Vec<_> = groups
                            .into_iter()
                            .map(|(g, rs)| {
                                // The unobserved suffix has no proof for a
                                // deeper split. Keep the witnessed child only.
                                let subtree = if omitted == 0 {
                                    tree(rs, depth + 1, cutoff, cfg)
                                } else {
                                    vec![(vec![], rs.iter().fold(0, |m, r| m | r.mask))]
                                };
                                (g, subtree)
                            })
                            .collect();
                        for (_, rows) in &mut children {
                            for (_, m) in rows {
                                if omitted & !*m != 0 {
                                    *m = UNKNOWN
                                }
                            }
                        }
                        if children.iter().all(|(_, t)| t == &children[0].1) {
                            return children.remove(0).1;
                        }
                        return children
                            .into_iter()
                            .flat_map(|(g, t)| {
                                t.into_iter().map(move |(mut gs, m)| {
                                    gs.insert(0, g);
                                    (gs, m)
                                })
                            })
                            .collect();
                    }
                }
            }
            vec![(vec![], mask)]
        }
        if !rows.is_empty() {
            let mut cutoff = false;
            for (gs, mask) in tree(
                rows.iter().collect(),
                0,
                &mut cutoff,
                self.origin.as_ref().map(|p| &p.0),
            ) {
                self.push(obs, gs, mask)
            }
            self.cutoffs += usize::from(cutoff);
        }
    }
    /// A prefix needs a positive instance, and must hold even on atoms
    /// where a named test was bypassed. Complements need complete verdicts.
    /// This test covers the entire support, including every observation.
    /// Every Borrowck predicate is refused. Only checker_asserts can speak.
    pub fn can_name(&self, _pred: &Predicate, guards: &[Guard], complement: bool) -> bool {
        let Some((_, d)) = &self.origin else {
            return false;
        };
        if d.view == View::Borrowck {
            return false;
        }
        if complement && (!self.maybe.is_empty() || !self.unknown.is_empty()) {
            return false;
        }
        let mut witnessed = false;
        for (i, a) in self.atoms.iter().enumerate() {
            if complement && self.yes.contains(&i) && !guards.iter().all(|g| a.guards.contains(g)) {
                return false;
            }
            if guards
                .iter()
                .any(|&g| a.guards.iter().any(|&h| g.same_test(h) && g != h))
            {
                continue;
            }
            if !self.yes.contains(&i) {
                return false;
            }
            witnessed |= guards.iter().all(|g| a.guards.contains(g));
        }
        witnessed
    }
    /// Borrowck conclusions join all histories at a cut. Only their reasons
    /// can use the path labels. Empty observations authorize no assertion.
    /// Permission is point-only. Throughout (including every stroke)
    /// is refused even with uniform yes support.
    pub fn checker_asserts(&self, obs: u32, pred: &Predicate) -> bool {
        let Some((cfg, d)) = &self.origin else {
            return false;
        };
        if d.view != View::Borrowck || !self.atoms.iter().any(|a| a.obs == obs) {
            return false;
        }
        let os = observations(&d.witness);
        let Some(o) = os.get(obs as usize) else {
            return false;
        };
        if !o.valid(&cfg.0) {
            return false;
        }
        let members: Vec<_> = os
            .iter()
            .enumerate()
            .filter(|(_, q)| {
                q.valid(&cfg.0)
                    && if o.span {
                        // Throughout quantifies a particular interval, including
                        // competing boundaries. A shorter run proves nothing here.
                        *q == o
                    } else {
                        !q.span && q.start == o.start
                    }
            })
            .collect();
        let mut ids = self
            .atoms
            .iter()
            .enumerate()
            .filter_map(|(i, a)| members.iter().any(|(j, _)| *j == a.obs as usize).then_some(i));
        match pred.kind() {
            PredKind::Restriction => ids.any(|i| self.yes.contains(&i) || self.maybe.contains(&i)),
            PredKind::Permission => {
                if o.span || d.window != Window::At || !ids.all(|i| self.yes.contains(&i)) {
                    return false;
                }
                if members.iter().any(|(j, q)| {
                    !q.span
                        && q.incoming.is_none()
                        && q.route.is_none()
                        && self.atoms.iter().any(|a| a.obs == *j as u32)
                }) {
                    return true;
                }
                let target = o.start.at();
                if target == rustc_middle::mir::START_BLOCK.start_location() {
                    return false;
                }
                let covered = |l| {
                    members.iter().any(|(j, q)| {
                        !q.span
                            && q.route.is_none()
                            && q.incoming == Some(l)
                            && self.atoms.iter().any(|a| a.obs == *j as u32)
                    })
                };
                if target.statement_index > 0 {
                    return covered(Location {
                        statement_index: target.statement_index - 1,
                        ..target
                    });
                }
                cfg.0
                    .blocks
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| b.exits.iter().any(|(_, t)| *t == target.block))
                    .all(|(i, b)| {
                        covered(Location {
                            block: BasicBlock::from_usize(i),
                            statement_index: b.steps.len() - 1,
                        })
                    })
            }
            _ => false,
        }
    }
    fn matching(&self, obs: u32, row: &Row) -> Option<usize> {
        self.atoms.iter().position(|a| {
            a.obs == obs
                && a.guards.iter().all(|g| match *g {
                    Skipped { at, epoch } => !row.open && !row.guards.iter().any(|h| h.decision() == Some((epoch, at))),
                    _ => row.guards.contains(g),
                })
        })
    }
    fn copy_uniform(&self, other: &Self, id: u32, flat: &mut Self, split: &mut Self) -> bool {
        let Some(i) = self.atoms.iter().position(|a| a.obs == id && a.guards.is_empty()) else {
            return false;
        };
        let mask = match self.mask(i) {
            YES => YES,
            NO => NO,
            _ => UNKNOWN, // a mixed witness need not survive splitting
        };
        for (j, a) in other.atoms.iter().enumerate().filter(|(_, a)| a.obs == id) {
            flat.push(id, a.guards.clone(), mask);
            split.push(id, a.guards.clone(), other.mask(j));
        }
        true
    }
    /// Intersections are witnessed by replay through the common domain.
    /// A maybe split across several intersections loses its existential proof.
    pub fn refine(&self, other: &Support) -> (Support, Support) {
        let unknown_like = |s: &Self| Self {
            origin: s.origin.clone(),
            atoms: s.atoms.clone(),
            unknown: (0..s.atoms.len()).collect(),
            ..Self::blank()
        };
        let (Some((cfg, dom)), Some((_, d))) = (&self.origin, &other.origin) else {
            return match (&self.origin, &other.origin) {
                (Some(_), None) => (self.clone(), unknown_like(self)),
                (None, Some(_)) => (unknown_like(other), other.clone()),
                _ => {
                    let n = self.atoms.len().max(other.atoms.len());
                    (Self::unknowns(n), Self::unknowns(n))
                }
            };
        };
        if dom != d {
            return (Self::missing(dom), Self::missing(d));
        }
        if self.atoms == other.atoms {
            return (self.clone(), other.clone());
        }
        let mut left = Self::new(cfg, dom);
        left.budget = Budget {
            nodes: self.budget.nodes.min(other.budget.nodes),
            labels: self.budget.labels.min(other.budget.labels),
        };
        let mut right = left.clone();
        for (obs, o) in observations(&dom.witness).iter().enumerate() {
            let id = obs as u32;
            let rows = replay(cfg, o, &[], &[self, other], &mut left);
            let Some(rows) = rows.filter(|rs| !rs.iter().any(|r| r.open && r.mask & UNKNOWN != 0)) else {
                // Replay ran out of work. The other operand already witnesses
                // every cell of an intersection with an unconditional atom.
                if self.copy_uniform(other, id, &mut left, &mut right)
                    || other.copy_uniform(self, id, &mut right, &mut left)
                {
                    continue;
                }
                for out in [&mut left, &mut right] {
                    out.push(id, vec![], UNKNOWN);
                }
                continue;
            };
            let pairs: BTreeSet<_> = rows
                .iter()
                .map(|r| (self.matching(id, r), other.matching(id, r)))
                .collect();
            if pairs.iter().any(|(i, j)| i.is_none() || j.is_none()) || rows.iter().any(|r| r.mask == UNKNOWN) {
                // Keep a separate complement for each missing intersection.
                // A replay truncated at a prefix is compatible with both
                // children. Do not use that prefix to manufacture a split.
                let mut todo = vec![(Vec::new(), rows.iter().collect::<Vec<_>>())];
                while let Some((guards, rs)) = todo.pop() {
                    let values: BTreeSet<_> = rs
                        .iter()
                        .map(|r| (self.matching(id, r), other.matching(id, r)))
                        .collect();
                    if values.len() > 1 {
                        let mut split = false;
                        for test in [self, other]
                            .into_iter()
                            .flat_map(|s| &s.atoms)
                            .filter(|a| a.obs == id)
                            .flat_map(|a| &a.guards)
                        {
                            let mut groups = BTreeMap::<Guard, Vec<&Row>>::new();
                            for &r in &rs {
                                let label = r.guards.iter().copied().find(|g| test.same_test(*g)).or_else(|| {
                                    let (epoch, at) = test.decision()?;
                                    (!r.open).then_some(Skipped { epoch, at })
                                });
                                let Some(label) = label else {
                                    groups.clear();
                                    break;
                                };
                                groups.entry(label).or_default().push(r);
                            }
                            if groups.len() > 1 {
                                for (g, sub) in groups {
                                    let mut path = guards.clone();
                                    path.push(g);
                                    todo.push((path, sub))
                                }
                                split = true;
                                break;
                            }
                        }
                        if split {
                            continue;
                        }
                    }
                    for (s, out) in [(self, &mut left), (other, &mut right)] {
                        let mut masks = rs.iter().map(|r| s.matching(id, r).map_or(UNKNOWN, |i| s.mask(i)));
                        let first = masks.next().unwrap_or(UNKNOWN);
                        let known = matches!(first, YES | NO) && masks.all(|m| m == first);
                        out.push(id, guards.clone(), if known { first } else { UNKNOWN });
                    }
                }
                continue;
            }
            for &(i, j) in &pairs {
                let (i, j) = (i.unwrap(), j.unwrap());
                let mut gs = self.atoms[i].guards.clone();
                for &g in &other.atoms[j].guards {
                    if !gs.contains(&g) {
                        gs.push(g)
                    }
                }
                let mask = |s: &Self, i, split| {
                    if split && s.maybe.contains(&i) {
                        UNKNOWN
                    } else {
                        s.mask(i)
                    }
                };
                left.push(
                    id,
                    gs.clone(),
                    mask(self, i, pairs.iter().any(|p| p.0 == Some(i) && p.1 != Some(j))),
                );
                right.push(
                    id,
                    gs,
                    mask(other, j, pairs.iter().any(|p| p.1 == Some(j) && p.0 != Some(i))),
                );
            }
        }
        right.cutoffs = left.cutoffs;
        right.invalid = left.invalid;
        right.irreducible = left.irreducible;
        (left, right)
    }
    /// State stays at its exact cut and window. Events on the same visit
    /// can be transported by replaying the destination paths. Cross-loop
    /// epochs lack an identity mapping. A source span also needs a proof
    /// that its stop won over re-entry and competing lanes. Point replay
    /// cannot supply that proof, so only identical spans transfer.
    pub fn rebase(&self, facts: &BodyFacts, from: &Domain, onto: &Domain, pred: &Predicate) -> Support {
        let Some(cfg) = &facts.cfgs[onto.view as usize] else {
            return Self::missing(onto);
        };
        let mut out = Self::new(cfg, onto);
        out.budget = self.budget;
        let src = observations(&from.witness);
        let dst = observations(&onto.witness);
        if dst.is_empty() {
            return Self::missing(onto);
        }
        for (i, o) in dst.iter().enumerate() {
            let id = i as u32;
            if self.origin.as_ref().is_none_or(|(_, d)| d != from)
                || from.body != onto.body
                || from.view != onto.view
                || !o.valid(&cfg.0)
                || o.span != (onto.window == Window::Throughout)
                || src.iter().any(|s| s.span != (from.window == Window::Throughout))
                || src.is_empty()
                || from.body != BodyId::new(facts.def_id, facts.func.clone())
            {
                out.push(id, vec![], UNKNOWN);
                continue;
            }
            if let Some(j) = src
                .iter()
                .position(|s| s == o && from.window == onto.window)
                .filter(|_| pred.kind() != PredKind::EventAtMark || src.len() == 1)
            {
                for (k, a) in self.atoms.iter().enumerate() {
                    if a.obs == j as u32 {
                        out.push(id, a.guards.clone(), self.mask(k))
                    }
                }
                continue;
            }
            if pred.kind() != PredKind::EventAtMark
                || src.iter().any(|s| s.span)
                || src
                    .iter()
                    .any(|s| !s.valid(&cfg.0) || cfg.0.inner(s.start.at().block) != cfg.0.inner(o.start.at().block))
            {
                out.push(id, vec![], UNKNOWN);
                continue;
            }
            let Some(mut rows) = replay(cfg, o, &src, &[self], &mut out) else {
                out.push(id, vec![], UNKNOWN);

                continue;
            };
            for r in &mut rows {
                if r.mask == UNKNOWN {
                    continue;
                }
                r.mask = NO;
                for &event in &r.events {
                    match self.matching(event, r).map(|j| self.mask(j)) {
                        Some(YES) => {
                            r.mask = YES;
                            break;
                        }
                        Some(NO) => {}
                        _ => r.mask = UNKNOWN,
                    }
                }
            }
            out.partition(id, &rows)
        }
        out
    }
}

#[test]
fn b5_panic_bypasses_switch() {
    use super::tests::{fixture, loc};
    fixture("bk1_book_pass", "pick", |f, _| {
        // list[0] can panic before comparing *other and *best.
        // A partition consisting only of switch outcomes misses [].
        let cfg = f.cfgs[View::Runtime as usize].as_ref().unwrap();
        assert!(!mandatory(cfg, loc(1, 10)));
    });
}
