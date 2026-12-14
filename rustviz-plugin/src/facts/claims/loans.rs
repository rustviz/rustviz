//! Loan queries on the frozen body. A location in live is an entry
//! point. Along an edge P -> Q the live-after test therefore samples Q.
//! Region membership alone does not establish that an issue ran.
use super::*;
use std::collections::BTreeMap;

#[derive(Debug, Default, Clone)]
pub(crate) struct Trace {
    pub place: Option<PlaceId>,
    pub parents: BTreeSet<usize>,
    pub live: BTreeSet<Location>,
    pub uses: BTreeMap<Location, BTreeSet<Local>>,
}

impl BodyFacts {
    pub(crate) fn loan_origin(&self, k: usize) -> Option<&LoanInfo> {
        self.loans.iter().find(|l| l.loan == k)
    }

    /// Follow both reborrows and borrows of carriers. Parents are
    /// sampled at issuance, not from a union of the holder's assignments.
    pub(crate) fn loans_rooted_at(&self, p: &PlaceId) -> BTreeSet<usize> {
        let mut ids = BTreeSet::new();
        loop {
            let n = ids.len();
            for l in &self.loans {
                if l.trace.place.as_ref().is_some_and(|origin| p.contains(origin))
                    || !ids.is_disjoint(&l.trace.parents)
                    || l.made_through.iter().any(|k| ids.contains(k))
                {
                    ids.insert(l.loan);
                }
            }
            if ids.len() == n { return ids }
        }
    }

    pub(crate) fn loan_live_after(&self, k: usize, successor: Location) -> Option<bool> {
        let t = &self.loan_origin(k)?.trace;
        t.place.as_ref()?;
        Some(t.live.contains(&successor))
    }

    pub(crate) fn holder_uses_loan_after(&self, k: usize, holder: Local, d: &Domain) -> Option<Support> {
        let l = self.loan_origin(k)?;
        l.trace.place.as_ref()?;
        Some(solve(self, d, &Later(l, holder), Budget::default()))
    }
}

struct Later<'a>(&'a LoanInfo, Local);
impl Monitor for Later<'_> {
    type S = bool;
    fn init(&self) -> bool { false }
    fn needs_via(&self, _: &bool) -> bool { false }
    fn step(&self, c: Cut, _: Option<(Location, BranchValue)>, phase: Phase, issued: &bool) -> Step<bool> {
        let Cut::At(at) = c else { return Step::Continue(*issued) };
        if phase == Phase::After {
            if !issued || self.0.issue == Some(at) || !self.0.trace.live.contains(&at) { return Step::No }
            if self.0.trace.uses.get(&at).is_some_and(|hs| hs.contains(&self.1)) { return Step::Yes }
        }
        Step::Continue(self.0.issue == Some(at) || *issued && self.0.trace.live.contains(&at))
    }
    fn at_end(&self, _: &bool) -> bool { false }
}

/// Observe an end on the release edge, before the successor's effect.
/// An issue in a sibling arm cannot establish a historical assertion.
pub(super) struct Check<'a>(pub &'a LoanInfo, pub Local, pub fam1::P);
impl Monitor for Check<'_> {
    type S = (bool, bool);
    fn init(&self) -> Self::S { (false, false) }
    fn needs_via(&self, _: &Self::S) -> bool { false }
    fn step(&self, c: Cut, _: Option<(Location, BranchValue)>, phase: Phase, s: &Self::S) -> Step<Self::S> {
        use fam1::P::*;
        let mut state = *s;
        let l = self.0;
        let at = c.at();
        if let Cut::At(_) = c {
            if l.issue == Some(at) { state = (true, false) }
            if state.0 && l.trace.uses.get(&at).is_some_and(|hs| hs.contains(&self.1)) { state.1 = true }
        }
        let live = l.trace.live.contains(&at);
        if phase == Phase::Inside {
            let holds = l.holders.iter().any(|p| p.local == self.1);
            let ok = state.0 && match self.2 {
                Origin => l.issue == Some(at) && l.lender_local == Some(self.1),
                Held => state.1 || holds,
                End => !live,
                Continues => live,
                LastHolderUse | Stops => {
                    if state.1 || self.2 == Stops && holds { return Step::Continue(state) }
                    false
                }
                _ => unreachable!(),
            };
            return if ok { Step::Yes } else { Step::No }
        }
        if phase == Phase::After && matches!(c,Cut::At(_)) {
            if !live || l.issue == Some(at) { return Step::Yes }
            if l.trace.uses.get(&at).is_some_and(|hs| hs.contains(&self.1)) { return Step::No }
        }
        Step::Continue(state)
    }
    fn at_end(&self, _: &Self::S) -> bool { true }
}
