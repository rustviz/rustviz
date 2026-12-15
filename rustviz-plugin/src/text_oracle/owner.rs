//! Reuse a forward must-initialization analysis across adjacent ownership
//! spans. This shortcut can only prove Yes. Leave conditional, cyclic,
//! ambiguous and negative results to the full product walk.
use super::*;
use std::cell::RefCell;

#[derive(Default)]
pub(super) struct Owners {
    predecessors: BTreeMap<u32, Vec<Loc>>,
    pub(super) finishes: BTreeSet<u32>,
    after: RefCell<BTreeMap<u32, BTreeSet<u32>>>,
}

impl Owners {
    pub fn new(
        m: &Mir,
        edges: &BTreeMap<u32, (Loc, Vec<Loc>)>,
        stable: &BTreeSet<u32>,
    ) -> Option<Self> {
        if !stable.is_empty() || m.steps.values().any(|s| s.range.is_some()) {
            return None;
        }
        let mut v = Self::default();
        for (&bb, &(term, ref succ)) in edges {
            if bb != 0 && !v.predecessors.contains_key(&bb) {
                continue;
            }
            for &(to, _) in succ {
                if to <= bb {
                    return None;
                }
                v.predecessors.entry(to).or_default().push(term);
            }
        }
        for (&bb, (term, succ)) in edges.iter().rev() {
            if m.steps[term].flag == "return" || succ.iter().any(|to| v.finishes.contains(&to.0)) {
                v.finishes.insert(bb);
            }
        }
        Some(v)
    }
    fn through(
        m: &Mir,
        l: u32,
        mut live: bool,
        start: Loc,
        end: Loc,
        throughout: bool,
    ) -> Option<bool> {
        for (_, s) in m.steps.range(start..=end) {
            if !s.defs.contains(&l) && !s.operands.iter().any(|(i, _, _)| *i == l) {
                continue;
            }
            if s.operands
                .iter()
                .any(|(i, k, _)| *i == l && matches!(k.as_str(), "Move" | "Drop"))
                || s.defs.contains(&l)
            {
                live = false;
            }
            // Only a whole-place normal installation can establish ownership.
            if operand(s, "Store") == Some(l) || destinations(s).any(|d| d == l) {
                live = true;
            }
            if throughout && !live {
                return None;
            }
        }
        Some(live)
    }
    fn after(&self, g: &Graph<'_>, l: u32) -> std::cell::Ref<'_, BTreeSet<u32>> {
        let m = &g.b.mir;
        let mut cache = self.after.borrow_mut();
        cache.entry(l).or_insert_with(|| {
            let mut set = BTreeSet::new();
            for (&bb, (term, _)) in &g.edges {
                let before = if bb == 0 {
                    l <= m.args
                } else if let Some(pred) = self.predecessors.get(&bb) {
                    pred.iter().all(|p| set.contains(&p.0))
                } else {
                    continue;
                };
                if Self::through(m, l, before, (bb, 0), *term, false) == Some(true) {
                    set.insert(bb);
                }
            }
            set
        });
        drop(cache);
        std::cell::Ref::map(self.after.borrow(), |cache| &cache[&l])
    }

    // A direct store and a stop within the same reachable block need
    // no graph traversal. The statement after the store is the first
    // interior sample. Exclude stops that could start another iteration.
    pub fn stored(&self, g: &Graph<'_>, l: u32, o: &Obs) -> Option<String> {
        let [stop] = o.stops.as_slice() else { return None };
        let (bb, i) = o.start.at;
        let m = &g.b.mir;
        if !o.arms.is_empty() || !o.avoid.is_empty()
            || o.start.via.is_some() || o.start.phase != Phase::AfterNormal
            || stop.via.is_some() || stop.phase != Phase::Before
            || stop.at.0 != bb || stop.at.1 <= i
            || !self.finishes.contains(&bb) || bb != 0 && !self.predecessors.contains_key(&bb)
            || operand(&m.steps[&o.start.at], "Store") != Some(l)
        {
            return None;
        }
        if stop.at.1 > i + 1 {
            Self::through(m, l, true, (bb, i+1), (bb, stop.at.1-1), true)?;
        }
        Some(format!("_{l} initialized from {} to {}", o.start.label(), stop.label()))
    }

    // Use the same must facts for a point on an acyclic graph. At a
    // Drop, sample *before* its effect. Never infer from the outgoing
    // state of the block that contains the point.
    pub fn point(&self, g: &Graph<'_>, l: u32, o: &Obs) -> Option<String> {
        let (bb, i) = o.start.at;
        if !o.stops.is_empty() || !o.arms.is_empty() || !o.avoid.is_empty()
            || o.start.via.is_some() || !matches!(o.start.phase, Phase::Before | Phase::At)
            || !self.finishes.contains(&bb)
        {
            return None;
        }
        let m = &g.b.mir;
        let mut live = if bb == 0 {
            l <= m.args
        } else {
            let incoming = self.predecessors.get(&bb)?;
            let after = self.after(g, l);
            incoming.iter().all(|p| after.contains(&p.0))
        };
        if i > 0 {
            live = Self::through(m, l, live, (bb, 0), (bb, i-1), false)?;
        }
        live.then(|| format!("_{l} initialized on every incoming execution at {}", o.start.label()))
    }
    pub fn prove(&self, g: &Graph<'_>, l: u32, o: &Obs) -> Option<String> {
        if !o.drawn || !o.arms.is_empty() {
            return None;
        }
        let [stop] = o.stops.as_slice() else {
            return None;
        };
        if o.avoid
            .iter()
            .any(|c| c.at >= o.start.at && c.at <= stop.at)
            || stop.phase != Phase::Before
            || stop.via.is_some()
            || !self.finishes.contains(&stop.at.0)
        {
            return None;
        }
        let m = &g.b.mir;
        let after = self.after(g, l);
        let start = match o.start {
            Cut {
                phase: Phase::Before,
                at: (bb, 0),
                via: Some(p),
            } if after.contains(&p.0) && self.predecessors.get(&bb)?.contains(&p) => (bb, 0),
            Cut {
                phase: Phase::AfterNormal,
                at,
                via: None,
            } if after.contains(&at.0) && g.edges[&at.0].0 == at => {
                match g.edges[&at.0].1.as_slice() {
                    [to] => *to,
                    _ => return None,
                }
            }
            _ => return None,
        };
        // A single straight-line continuation to the exclusive stop.
        let mut at = start;
        loop {
            if at == stop.at {
                break;
            }
            let (term, succ) = &g.edges[&at.0];
            if at.0 == stop.at.0 {
                Self::through(m, l, true, at, (at.0, stop.at.1.checked_sub(1)?), true)?;
                break;
            }
            Self::through(m, l, true, at, *term, true)?;
            let [to] = succ.as_slice() else { return None };
            at = *to;
        }
        Some(format!(
            "_{l} initialized on every incoming execution from {} to {}",
            o.start.label(),
            stop.label()
        ))
    }
}
