//! Partition operations. Never infer feasibility from syntactic guard
//! compatibility, nor transport a mixed existential into a strict subset.
use super::*;
use solver::{observations, replay, Row, NO, UNKNOWN, YES};
use std::collections::BTreeMap;
use Guard::*;

impl Guard {
    fn same_test(self, other: Self) -> bool {
        match (self, other) {
            (Edge { epoch: a, at: x, .. }, Edge { epoch: b, at: y, .. }) => a == b && x == y,
            (EnteredInitial(a) | EnteredBackedge(a), EnteredInitial(b) | EnteredBackedge(b)) => a == b,
            (
                LatchAgain { lp: a, visit: x } | LatchExit { lp: a, visit: x, .. },
                LatchAgain { lp: b, visit: y } | LatchExit { lp: b, visit: y, .. },
            ) => a == b && x == y,
            _ => false,
        }
    }
}
impl Support {
    pub(super) fn unresolved() -> Self {
        let mut out = Self::default();
        out.push(0, vec![], UNKNOWN);
        out
    }
    pub(super) fn new(cfg: &Cfg, d: &Domain) -> Self {
        Self { origin: Some((cfg.clone(), d.clone())), ..Self::default() }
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
    /// A test may split a class only if every member evaluated it. Collapse
    /// equivalent subtrees, including decisions hidden by a reconvergence.
    pub(super) fn partition(&mut self, obs: u32, rows: &[Row]) {
        fn tree(rows: Vec<&Row>, depth: usize) -> Vec<(Vec<Guard>, u8)> {
            let mask = rows.iter().fold(0, |b, r| b | r.mask);
            if mask.count_ones() > 1 && depth < 128 {
                for &test in &rows[0].guards {
                    let mut groups = BTreeMap::<Guard, Vec<&Row>>::new();
                    for r in &rows {
                        let Some(&g) = r.guards.iter().find(|g| test.same_test(**g)) else {
                            groups.clear();
                            break;
                        };
                        groups.entry(g).or_default().push(*r);
                    }
                    if groups.len() < 2 {
                        continue;
                    }
                    let mut children: Vec<_> = groups.into_iter().map(|(g, rs)| (g, tree(rs, depth + 1))).collect();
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
            vec![(vec![], mask)]
        }
        if !rows.is_empty() {
            for (gs, mask) in tree(rows.iter().collect(), 0) {
                self.push(obs, gs, mask)
            }
        }
    }
    /// A prefix needs a positive instance, and must hold even on atoms
    /// where a named test was bypassed. Complements need complete verdicts.
    pub fn can_name(&self, guards: &[Guard], complement: bool) -> bool {
        if complement && (!self.maybe.is_empty() || !self.unknown.is_empty()) {
            return false;
        }
        let mut witnessed = false;
        for (i, a) in self.atoms.iter().enumerate() {
            if guards.iter().any(|&g| a.guards.iter().any(|&h| g.same_test(h) && g != h)) {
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
    pub fn checker_asserts(&self, obs: u32, pred: &Predicate) -> bool {
        let mut ids = self.atoms.iter().enumerate().filter_map(|(i, a)| (a.obs == obs).then_some(i)).peekable();
        if ids.peek().is_none() {
            return false;
        }
        match pred.kind() {
            PredKind::Restriction => ids.any(|i| self.yes.contains(&i) || self.maybe.contains(&i)),
            PredKind::Permission => ids.all(|i| self.yes.contains(&i)),
            _ => false,
        }
    }
    fn matching(&self, obs: u32, row: &Row) -> Option<usize> {
        self.atoms.iter().position(|a| a.obs == obs && a.guards.iter().all(|g| row.guards.contains(g)))
    }
    /// Intersections are witnessed by replay through the common domain.
    /// A maybe split across several intersections loses its existential proof.
    pub fn refine(&self, other: &Support) -> (Support, Support) {
        let (Some((cfg, dom)), Some((_, d))) = (&self.origin, &other.origin) else {
            return (Self::unresolved(), Self::unresolved());
        };
        if dom != d {
            return (Self::unresolved(), Self::unresolved());
        }
        if self.atoms == other.atoms {
            return (self.clone(), other.clone());
        }
        let mut left = Self::new(cfg, dom);
        let mut right = left.clone();
        for (obs, o) in observations(&dom.witness).iter().enumerate() {
            let id = obs as u32;
            let Some(rows) = replay(cfg, o, &[]) else {
                for out in [&mut left, &mut right] {
                    out.push(id, vec![], UNKNOWN);
                    out.cutoffs += 1
                }
                continue;
            };
            let pairs: BTreeSet<_> = rows.iter().map(|r| (self.matching(id, r), other.matching(id, r))).collect();
            for &(i, j) in &pairs {
                let (Some(i), Some(j)) = (i, j) else { return (Self::unresolved(), Self::unresolved()) };
                let mut gs = self.atoms[i].guards.clone();
                for &g in &other.atoms[j].guards {
                    if !gs.contains(&g) {
                        gs.push(g)
                    }
                }
                let mask = |s: &Self, i, split| if split && s.maybe.contains(&i) { UNKNOWN } else { s.mask(i) };
                left.push(id, gs.clone(), mask(self, i, pairs.iter().any(|p| p.0 == Some(i) && p.1 != Some(j))));
                right.push(id, gs, mask(other, j, pairs.iter().any(|p| p.1 == Some(j) && p.0 != Some(i))));
            }
        }
        (left, right)
    }
    /// State stays at its exact cut and window. Events on the same visit
    /// can be transported by replaying the destination paths. Cross-loop
    /// epochs lack an identity mapping, so they are unresolved.
    pub fn rebase(&self, facts: &BodyFacts, from: &Domain, onto: &Domain, kind: PredKind) -> Support {
        let Some(cfg) = &facts.cfgs[onto.view as usize] else { return Self::unresolved() };
        let mut out = Self::new(cfg, onto);
        let src = observations(&from.witness);
        let dst = observations(&onto.witness);
        if dst.is_empty() {
            return Self::unresolved();
        }
        for (i, o) in dst.iter().enumerate() {
            let id = i as u32;
            if from.body != onto.body
                || from.view != onto.view
                || src.is_empty()
                || from.body != BodyId::new(facts.def_id, facts.func.clone())
            {
                out.push(id, vec![], UNKNOWN);
                continue;
            }
            if let Some(j) = src.iter().position(|s| s == o && from.window == onto.window) {
                for (k, a) in self.atoms.iter().enumerate() {
                    if a.obs == j as u32 {
                        out.push(id, a.guards.clone(), self.mask(k))
                    }
                }
                continue;
            }
            if kind != PredKind::EventAtMark
                || src
                    .iter()
                    .any(|s| !s.valid(&cfg.0) || cfg.0.inner(s.start.at().block) != cfg.0.inner(o.start.at().block))
            {
                out.push(id, vec![], UNKNOWN);
                continue;
            }
            let Some(mut rows) = replay(cfg, o, &src) else {
                out.push(id, vec![], UNKNOWN);
                out.cutoffs += 1;
                continue;
            };
            for r in &mut rows {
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
