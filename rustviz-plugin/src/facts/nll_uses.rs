//! hfix1: which variables rustc's borrow checker counts as using a loan,
//! and where, from its own input facts (`-Znll-facts`'s relations, as
//! `BodyWithBorrowckFacts::input_facts`). The tooltips' "last used at Ln by
//! X", "X doesn't use it again" and "A stays borrowed while X is in use"
//! are statements about these facts, so they are read from here, never
//! from names or rows:
//!
//! - a loan's **holders**: the locals with a region in their type that the
//!   loan's region flows into along the outlives constraints
//!   (`subset_base`: a loan in `'a` flows into `'b` for `'a: 'b`), never
//!   out of a universal region (a signature's lifetime outlives the body);
//! - **uses**: `var_used_at`, and `var_dropped_at` where the drop reads a
//!   region of the local (`drop_of_var_derefs_origin`). NLL's liveness is
//!   per local: a read of `t.1` is a use of `t`, and keeps a loan held in
//!   `t.0` live (rustc tracks the local as a whole).
//!
//! Unwind (cleanup) blocks are left out, as the timeline leaves them out.
use polonius_engine::FactTypes;
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, BorrowIndex, RustcFacts};
use rustc_middle::mir::{BasicBlock, Body, Local, Location, StatementKind};
type RegionVid = <RustcFacts as FactTypes>::Origin;
use std::collections::{BTreeMap, BTreeSet};

/// The use facts of one body, indexed once.
pub(crate) struct NllUses {
    /// Region -> the regions it flows into (`'a: 'b`).
    flows: BTreeMap<RegionVid, Vec<RegionVid>>,
    universal: BTreeSet<RegionVid>,
    issued: BTreeMap<BorrowIndex, (RegionVid, Location)>,
    /// Local -> the regions of its type (use and drop).
    origins: BTreeMap<Local, BTreeSet<RegionVid>>,
    /// Location -> the locals used there (a drop that reads a region too).
    uses: BTreeMap<Location, BTreeSet<Local>>,
}

impl NllUses {
    pub(crate) fn new(bwf: &BodyWithBorrowckFacts<'_>) -> Option<Self> {
        let f = bwf.input_facts.as_ref()?;
        let t = bwf.location_table.as_ref()?;
        let loc = |p| t.to_location(p);
        let mut flows: BTreeMap<RegionVid, Vec<RegionVid>> = BTreeMap::new();
        for (a, b, _) in &f.subset_base { flows.entry(*a).or_default().push(*b); }
        let universal = f.universal_region.iter().copied().collect();
        let issued = f.loan_issued_at.iter().map(|(o, l, p)| (*l, (*o, loc(*p)))).collect();
        let mut origins: BTreeMap<Local, BTreeSet<RegionVid>> = BTreeMap::new();
        for (v, o) in &f.use_of_var_derefs_origin { origins.entry(*v).or_default().insert(*o); }
        let mut drops: BTreeMap<Local, BTreeSet<RegionVid>> = BTreeMap::new();
        for (v, o) in &f.drop_of_var_derefs_origin { drops.entry(*v).or_default().insert(*o); }
        let mut uses: BTreeMap<Location, BTreeSet<Local>> = BTreeMap::new();
        for (v, p) in &f.var_used_at { uses.entry(loc(*p)).or_default().insert(*v); }
        for (v, p) in &f.var_dropped_at {
            if drops.get(v).is_some_and(|os| !os.is_empty()) { uses.entry(loc(*p)).or_default().insert(*v); }
        }
        for (v, os) in drops { origins.entry(v).or_default().extend(os); }
        Some(NllUses { flows, universal, issued, origins, uses })
    }

    /// Where the loan was issued (borrowck tracks it).
    pub(crate) fn issue(&self, loan: usize) -> Option<Location> {
        self.issued.get(&BorrowIndex::from_usize(loan)).map(|(_, at)| *at)
    }

    /// The locals the loan flows into.
    pub(crate) fn holders(&self, loan: usize) -> BTreeSet<Local> {
        let Some(&(r0, _)) = self.issued.get(&BorrowIndex::from_usize(loan)) else { return BTreeSet::new() };
        let mut seen = BTreeSet::from([r0]);
        let mut work = vec![r0];
        while let Some(r) = work.pop() {
            if r != r0 && self.universal.contains(&r) { continue; }
            for n in self.flows.get(&r).into_iter().flatten() {
                if seen.insert(*n) { work.push(*n); }
            }
        }
        self.origins.iter().filter(|(_, os)| !os.is_disjoint(&seen)).map(|(v, _)| *v).collect()
    }

    /// Whether `local` is used at `at`.
    pub(crate) fn used(&self, at: Location, local: Local) -> bool {
        self.uses.get(&at).is_some_and(|u| u.contains(&local))
    }

    /// The nearest uses of the loan walking back from `from` (inclusive)
    /// to its issue, by any of `holders` (the named ones a sentence could
    /// name): on each path, the first such use. A `FakeRead` (a `let`'s
    /// check of its new binding) is no use here: `let b = a;` uses a.
    /// `None` where the loan isn't one borrowck tracks.
    pub(crate) fn nearest_uses(&self, body: &Body<'_>, loan: usize, from: Location, holders: &BTreeSet<Local>) -> Option<BTreeSet<(Local, Location)>> {
        let issue = self.issue(loan)?;
        let mut out = BTreeSet::new();
        let mut seen = BTreeSet::from([from]);
        let mut work = vec![from];
        while let Some(at) = work.pop() {
            let fake = body[at.block].statements.get(at.statement_index).is_some_and(|s| matches!(s.kind, StatementKind::FakeRead(_)));
            let here: Vec<Local> = self.uses.get(&at).into_iter().flatten().filter(|l| holders.contains(l)).copied().collect();
            if !here.is_empty() && !fake {
                out.extend(here.into_iter().map(|l| (l, at)));
                continue;
            }
            if at == issue { continue; }
            for p in predecessors(body, at) {
                if seen.insert(p) { work.push(p); }
            }
        }
        Some(out)
    }

    /// The first uses of `local` on each path forward from `from`
    /// (inclusive).
    pub(crate) fn next_uses(&self, body: &Body<'_>, from: Location, local: Local) -> BTreeSet<Location> {
        let mut out = BTreeSet::new();
        let mut seen = BTreeSet::from([from]);
        let mut work = vec![from];
        while let Some(at) = work.pop() {
            if self.used(at, local) { out.insert(at); continue; }
            for s in successors(body, at) { if seen.insert(s) { work.push(s); } }
        }
        out
    }
}

fn cleanup(body: &Body<'_>, b: BasicBlock) -> bool {
    body.basic_blocks[b].is_cleanup
}

fn predecessors(body: &Body<'_>, at: Location) -> Vec<Location> {
    if at.statement_index > 0 { return vec![Location { statement_index: at.statement_index - 1, ..at }]; }
    crate::facts::graph::incoming(body, at.block).iter().copied().filter(|b| !cleanup(body, *b))
        .map(|b| body.terminator_loc(b)).collect()
}

fn successors(body: &Body<'_>, at: Location) -> Vec<Location> {
    if at.statement_index < body[at.block].statements.len() { return vec![at.successor_within_block()]; }
    super::graph::View::CheckedNormal.successors(body, at.block).into_iter().map(|b| b.start_location()).collect()
}

/// hfix1 C4: per row, the variables rustc counts as used after the row,
/// for the renderer, which has no MIR: "A stays borrowed while X is in
/// use" on a stroke after row R is true only where X is used after R.
#[derive(Debug, Default, Clone)]
pub(crate) struct NllRows {
    pub(crate) invalidations: BTreeMap<Local, BTreeSet<Location>>,
    /// Row -> the named locals (a temporary borrowing one counting as it) used at a point reachable from a point on
    /// or before the row once the path has gone past it (a later row, or
    /// back around a loop).
    after: BTreeMap<usize, BTreeSet<Local>>,
    /// Row -> the named locals (a temporary borrowing one counting as it) used on it.
    on: BTreeMap<usize, BTreeSet<Local>>,
    /// Loan -> the named locals rustc's facts carry it into.
    holders: BTreeMap<usize, BTreeSet<Local>>,
    /// Named local -> the first row a value is stored in it.
    first_store: BTreeMap<Local, usize>,
    /// Location -> the named locals (a temporary borrowing one counting as it) used at a location reachable from it
    /// (strictly after it, around a loop too): the ones live there.
    live_after: BTreeMap<Location, BTreeSet<Local>>,
    /// Location -> the named locals (a temporary borrowing one counting as it) used at it.
    used_at: BTreeMap<Location, BTreeSet<Local>>,
    /// Location -> the named locals stored on some path to it, before it.
    stored_before: BTreeMap<Location, BTreeSet<Local>>,
    /// Location -> the named local it stores (an assignment or a call's
    /// destination).
    stored_at: BTreeMap<Location, BTreeSet<Local>>,
    pub(crate) names: BTreeMap<Local, String>,
}

mod reference_ends;

impl NllRows {
    /// `row`: the body's row of a MIR location (its row model's).
    pub(crate) fn new<'tcx>(body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>,
        names: &BTreeMap<Local, String>, row: &dyn Fn(Location) -> usize) -> Self {
        let Some(nll) = crate::portable::nll_uses(bwf) else { return NllRows::default() };
        // (Only locals a tooltip can name: a binding with a non-empty name.)
        let names: BTreeMap<Local, String> = names.iter().filter(|(_, n)| !n.is_empty()).map(|(l, n)| (*l, n.clone())).collect();
        let mut locs: Vec<Location> = Vec::new();
        for (bb, data) in body.basic_blocks.iter_enumerated() {
            if data.is_cleanup { continue; }
            for i in 0..=data.statements.len() { locs.push(Location { block: bb, statement_index: i }); }
        }
        let row_of: BTreeMap<Location, usize> = locs.iter().map(|l| (*l, row(*l))).collect();
        // (A temporary that borrows a variable, the `&o` a `println!("{}
        // {}", o, cols.len())` takes before `len` and reads after it: its
        // uses read the variable, so they count as the variable's.)
        let mut borrow_of: BTreeMap<Local, Local> = BTreeMap::new();
        for data in body.basic_blocks.iter() {
            for st in &data.statements {
                if let StatementKind::Assign(a) = &st.kind {
                    if let rustc_middle::mir::Rvalue::Ref(_, _, place) = &a.1 {
                        // (Of the variable itself, not through it: `&mut *rb` borrows
                        // what rb points to and doesn't read rb later.)
                        if a.0.projection.is_empty() && !names.contains_key(&a.0.local) && names.contains_key(&place.local)
                            && !place.projection.iter().any(|e| matches!(e, rustc_middle::mir::ProjectionElem::Deref)) {
                            borrow_of.insert(a.0.local, place.local);
                        }
                    }
                }
            }
        }
        let used = |at: &Location| nll.uses.get(at).into_iter().flatten()
            .filter_map(|l| if names.contains_key(l) { Some(*l) } else { borrow_of.get(l).copied() }).collect::<Vec<_>>();
        let mut on: BTreeMap<usize, BTreeSet<Local>> = BTreeMap::new();
        let mut by_row: BTreeMap<usize, Vec<Location>> = BTreeMap::new();
        for l in &locs {
            on.entry(row_of[l]).or_default().extend(used(l));
            by_row.entry(row_of[l]).or_default().push(*l);
        }
        // (Per location: liveness backwards, stores forwards, to a fixpoint.)
        let used_at: BTreeMap<Location, BTreeSet<Local>> = locs.iter().map(|l| (*l, used(l).into_iter().collect())).collect();
        let mut live_after: BTreeMap<Location, BTreeSet<Local>> = BTreeMap::new();
        // An outstanding visit already reads the latest sets from all
        // neighbours. Schedule each location at most once at a time,
        // starting backwards for uses and forwards for stores.
        let mut work: Vec<Location> = locs.clone();
        let mut pending: rustc_data_structures::fx::FxHashSet<_> = work.iter().copied().collect();
        while let Some(at) = work.pop() {
            pending.remove(&at);
            let out: BTreeSet<Local> = successors(body, at).iter()
                .flat_map(|s| used_at.get(s).into_iter().flatten().chain(live_after.get(s).into_iter().flatten()).copied()).collect();
            if live_after.get(&at) != Some(&out) {
                live_after.insert(at, out);
                work.extend(predecessors(body, at).into_iter().filter(|p| pending.insert(*p)));
            }
        }
        // (From every point on or before the row, not just the row's own:
        // a row like `} else {` may hold only the other arm's code, while
        // the stroke drawn from it enters this arm. A path from a point on
        // or before row r goes past it first along an edge s -> m with
        // row(s) <= r < row(m); what it uses from there on is m's uses and
        // what is live after m. So each such edge adds those to every row
        // it crosses.)
        let mut after: BTreeMap<usize, BTreeSet<Local>> = BTreeMap::new();
        // (Every row in the body's span: one with no MIR of its own, `};`,
        // still has code after it.)
        let span = by_row.keys().next().copied().zip(by_row.keys().next_back().copied());
        for r in span.into_iter().flat_map(|(lo, hi)| lo..=hi) { after.insert(r, BTreeSet::new()); }
        for s in &locs {
            let rs = row_of[s];
            for m in successors(body, *s) {
                let rm = row_of[&m];
                if rm <= rs { continue; }
                let from_m: BTreeSet<Local> = used_at.get(&m).into_iter().flatten().chain(live_after.get(&m).into_iter().flatten()).copied().collect();
                if from_m.is_empty() { continue; }
                for (_, out) in after.range_mut(rs..rm) { out.extend(from_m.iter().copied()); }
            }
        }
        let holders = nll.issued.keys().map(|k| (k.index(), nll.holders(k.index()).into_iter().filter(|l| names.contains_key(l)).collect())).collect();
        let mut first_store: BTreeMap<Local, usize> = BTreeMap::new();
        let mut stored_at: BTreeMap<Location, BTreeSet<Local>> = BTreeMap::new();
        for l in &locs {
            let data = &body[l.block];
            let stored = match data.statements.get(l.statement_index).map(|s| &s.kind) {
                Some(StatementKind::Assign(a)) => Some(a.0.local),
                Some(_) => None,
                None => match &data.terminator().kind {
                    rustc_middle::mir::TerminatorKind::Call { destination, .. } => Some(destination.local),
                    _ => None,
                },
            };
            if let Some(local) = stored.filter(|x| names.contains_key(x)) {
                let r = row_of[l];
                first_store.entry(local).and_modify(|f| *f = (*f).min(r)).or_insert(r);
                stored_at.entry(*l).or_default().insert(local);
            }
        }
        let mut stored_by: BTreeMap<Location, BTreeSet<Local>> = BTreeMap::new();
        work.extend(locs.iter().rev().copied());
        pending.extend(work.iter().copied());
        while let Some(at) = work.pop() {
            pending.remove(&at);
            let out: BTreeSet<Local> = predecessors(body, at).iter().flat_map(|p| stored_by.get(p).into_iter().flatten().copied())
                .chain(stored_at.get(&at).into_iter().flatten().copied()).collect();
            if stored_by.get(&at) != Some(&out) {
                stored_by.insert(at, out);
                work.extend(successors(body, at).into_iter().filter(|s| pending.insert(*s)));
            }
        }
        let stored_before = locs.iter().map(|l| (*l, predecessors(body, *l).iter()
            .flat_map(|p| stored_by.get(p).into_iter().flatten().copied()).collect())).collect();
        let invalidations = Self::invalidated_references(body, bwf, &holders, &stored_before);
        NllRows { invalidations, after, on, holders, first_store, live_after, used_at, stored_before, stored_at, names }
    }

    /// Whether rustc tracks the loan (it has facts of its own).
    pub(crate) fn tracks(&self, loan: usize) -> bool {
        self.holders.contains_key(&loan)
    }

    /// Whether `local` is used after row `row` (a stroke that starts after
    /// it) or, with `on_row`, on it too (a mark on the row).
    pub(crate) fn used_after(&self, row: usize, local: Local, on_row: bool) -> bool {
        self.after.get(&row).is_some_and(|ls| ls.contains(&local)) || on_row && self.on.get(&row).is_some_and(|ls| ls.contains(&local))
    }

    /// Whether `local` is used after location `at` has run (`at`, a cell's
    /// exit), or, with `inclusive`, at `at` or after it (a cell before
    /// `at` runs).
    /// (A location it has no facts for, a cleanup block's, counts as a use.)
    pub(crate) fn used_from(&self, at: Location, local: Local, inclusive: bool) -> bool {
        self.live_after.get(&at).is_none_or(|ls| ls.contains(&local))
            || inclusive && self.used_at.get(&at).is_some_and(|ls| ls.contains(&local))
    }

    /// The named locals other than `except` that rustc's facts carry the
    /// loan into, stored on some path to `at` (before it, with
    /// `inclusive`) and used after it (`used_from`): the variables
    /// keeping the loan there.
    pub(crate) fn keepers_at(&self, loan: usize, at: Location, inclusive: bool, except: &dyn Fn(Local) -> bool) -> Vec<Local> {
        self.holders.get(&loan).into_iter().flatten().copied()
            .filter(|l| !except(*l) && self.stored_by(at, *l, inclusive) && self.used_from(at, *l, inclusive))
            .collect()
    }

    /// Whether `local` is given a value on some path to `at`: by the time
    /// `at` has run, or, with `inclusive`, before it.
    pub(crate) fn stored_by(&self, at: Location, local: Local, inclusive: bool) -> bool {
        self.stored_before.get(&at).is_some_and(|s| s.contains(&local))
            || !inclusive && self.stored_at.get(&at).is_some_and(|s| s.contains(&local))
    }

    /// The named locals other than `except` that rustc's facts carry the
    /// loan into, that were given a value by row `row` and are used after
    /// it (`on_row`: or on it): the variables keeping the loan there.
    pub(crate) fn keepers(&self, loan: usize, row: usize, on_row: bool, except: &dyn Fn(Local) -> bool) -> Vec<Local> {
        self.holders.get(&loan).into_iter().flatten().copied()
            .filter(|l| !except(*l) && self.first_store.get(l).is_some_and(|f| *f <= row) && self.used_after(row, *l, on_row))
            .collect()
    }
}
