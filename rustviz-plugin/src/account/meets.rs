//! A dot where paths only meet: nothing happens to the variable there, but
//! the paths can bring different things. The dot says what holds behind it.
use super::claim::{Claim, Sentence, Text};
use super::ways::Spot;
use super::*;
use crate::facts::marks::{Mark, MarkKind};
use crate::facts::{graph, SegmentPoint};
use rustc_middle::mir::BasicBlock;

/// Tells it on the marks that have no text yet. A dot stays silent if all
/// paths bring the same: it marks nothing.
pub(super) fn tell(accounts: &BTreeMap<u32, Account<'_, '_>>, marks: &[Mark], texts: &mut [Text]) {
    for (m, text) in marks.iter().zip(texts).filter(|(m, t)| m.kind == MarkKind::Dot && m.events.is_empty() && t.is_empty()) {
        let Some(a) = m.body.and_then(|b| accounts.get(&b)) else { continue };
        if let Some(claims) = a.where_paths_meet(m) { *text = std::iter::once(Claim::PathsMeet).chain(claims).map(Sentence::from).collect(); }
    }
}

impl Account<'_, '_> {
    fn where_paths_meet(&self, m: &Mark) -> Option<Vec<Claim>> {
        let p = m.column()?.places.first()?;
        let name = self.facts.column(p).map_or(m.column()?.label.as_str(), |c| c.name.as_str());
        let (first, last) = m.rows.map(|(a, b)| (a.0, b.0 + 1))?;
        let into = m.path.on.iter().find_map(|c| self.meeting(c.at))?;
        let at = |spot: Spot| self.state(None, p, name, first, Some(spot), last);
        let mut ways = self.ways_into(into).into_iter().map(|b| at((self.body.terminator_loc(b), Some(into))));
        let one = ways.next()?;
        if ways.all(|w| w == one) { return None; }
        at((into.start_location(), None))
    }

    fn ways_into(&self, b: BasicBlock) -> Vec<BasicBlock> {
        self.body.basic_blocks.predecessors()[b].iter().copied()
            .filter(|p| !self.body[*p].is_cleanup && !self.facts.dead_blocks.contains(p) && graph::executable(self.body, *p).contains(&b)).collect()
    }

    /// The block several paths enter, at this point or on the one way to it.
    fn meeting(&self, at: SegmentPoint) -> Option<BasicBlock> {
        let mut b = match at { SegmentPoint::Before(l) | SegmentPoint::After(l) => l.block, SegmentPoint::Edge { to, .. } => to.block };
        for _ in 0..12 {
            match self.ways_into(b)[..] { [one] => b = one, [] => return None, _ => return Some(b) }
        }
        None
    }
}
