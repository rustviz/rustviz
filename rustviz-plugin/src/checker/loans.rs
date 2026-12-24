//! Which live origin keeps a loan. NLL is authoritative for restrictions.
//! The borrow in force is never inferred from the holder's reference type.
//! Polonius input also tells us what would invalidate a loan if a new use
//! extended it beyond its present end.
use super::*;
use crate::loan_flow::Origin;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Kept {
    pub loan: usize,
    pub by: Slot,
    pub for_drop: bool,
    pub chain: usize,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Release {
    pub loan: usize,
    pub at: Point,
    /// No edge means the function ends here.
    pub edge: Option<Way>,
    /// Every normal successor loses the loan.
    pub certain: bool,
    pub last: Vec<Slot>,
}

/// The start origin belongs to the loan. The end origin is live because
/// of a use or a drop. Every adjacent pair is a subset_base fact. The
/// evidence at each point distinguishes values in origin_contains_loan_at
/// from restrictions in force through a live origin of a tied variable.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Chain {
    pub loan: usize,
    pub region: usize,
    pub via: Vec<usize>,
}

#[derive(Default)]
pub(crate) struct Relations {
    /// A live, possibly temporary local whose type contains the origin.
    pub kept: Vec<Vec<Kept>>,
    /// A variable whose lifetime keeps a restriction in force even
    /// when the value that once carried it no longer does. Such a tie
    /// explains the restriction. It does not imply a store of a pointer.
    pub tied: Vec<Vec<Kept>>,
    pub chains: Vec<Chain>,
    pub invalidates: Vec<Vec<usize>>,
    /// The borrowed place ceases to denote the storage of this loan.
    /// This can happen without a conflicting use, e.g. replacing r
    /// after making a reference to *r.
    pub kills: Vec<Vec<usize>>,
    pub ends: Vec<Release>,
    pub returned: BTreeSet<usize>,
    /// What a fresh store receives, also when no further use keeps it
    /// live. The destination can have a different type from the source.
    pub assigned: Vec<Vec<usize>>,
}

impl Relations {
    pub fn reasons(&self,n:Point)->impl Iterator<Item=&Kept> {
        self.kept[n].iter().chain(&self.tied[n])
    }

    pub fn holders(&self, n: Point, loan: usize) -> impl Iterator<Item=Slot> + '_ {
        self.kept[n].iter().filter(move |k| k.loan == loan).map(|k| k.by)
    }
}

/// The constraints on a type are used for the value written into it, also
/// for a dead store where the variable isn't live on any outgoing edge.
struct Subsets {
    edges: BTreeMap<usize, Vec<usize>>,
    rows: BTreeMap<usize, BTreeMap<usize,usize>>,
}
impl Subsets {
    fn from(&mut self, start: usize) -> &BTreeMap<usize,usize> {
        self.rows.entry(start).or_insert_with(|| {
            let mut seen = BTreeMap::from([(start,start)]);
            let mut work = std::collections::VecDeque::from([start]);
            while let Some(r) = work.pop_front() {
                crate::checker::budget::Work::Holds.charge(1);
                for &s in self.edges.get(&r).into_iter().flatten() {
                    if let std::collections::btree_map::Entry::Vacant(e) = seen.entry(s) {
                        e.insert(r);
                        work.push_back(s);
                    }
                }
            }
            seen
        })
    }

    fn chain(&mut self, l: &Borrow, region: usize) -> Chain {
        let parents = self.from(l.region);
        let mut via = vec![region];
        let mut v = region;
        while v != l.region {
            let Some(&parent) = parents.get(&v) else { via.clear(); break };
            v = parent;
            via.push(v);
        }
        via.reverse();
        Chain { loan: l.id, region, via }
    }
}

pub(super) fn analyze(raw: &BodyWithBorrowckFacts<'_>, g: &Graph, places: &Places<'_>,
                      steps: &[Step], loans: &[Borrow], flow: &Flow) -> Relations {
    let size = g.nodes.len();
    let mut rel = Relations { kills: vec![vec![]; size], invalidates: vec![vec![]; size], kept: vec![vec![]; size], tied: vec![vec![]; size],
        assigned: vec![vec![]; size], ..Default::default() };
    let (Some(input), Some(table)) = (raw.input_facts.as_deref(), raw.location_table.as_ref()) else { return rel };
    if loans.is_empty() { return rel; }
    // Add labels only for reference values outside rustc's conflict set.
    // They identify where those values live, never a missing restriction.
    let labels: Vec<_> = loans.iter().filter(|l| !l.tracked).map(|l| {
        let point = match l.source {
            Source::Parameter => table.start_index(l.made),
            _ => table.mid_index(l.made),
        };
        (Origin::from_usize(l.region), rustc_borrowck::consumers::BorrowIndex::from_usize(l.id), point)
    }).collect();
    let full = if labels.is_empty() {
        crate::checker::session::full_polonius(raw.body.source.def_id(), input)
    } else { Rc::new(crate::loan_flow::with_labels(input, &labels)) };
    for &(point, id) in &input.loan_invalidated_at {
        if let Some(n) = g.id(table.to_location(point)) { rel.invalidates[n].push(id.index()); }
    }
    for &(id, point) in &input.loan_killed_at {
        if let Some(n) = g.id(table.to_location(point)) { rel.kills[n].push(id.index()); }
    }
    let mut by_drop = BTreeMap::<Local, Vec<Origin>>::new();
    for &(l, r) in &input.drop_of_var_derefs_origin { by_drop.entry(l).or_default().push(r); }
    let mut by_use = BTreeMap::<Local, Vec<Origin>>::new();
    for &(l, r) in &input.use_of_var_derefs_origin { by_use.entry(l).or_default().push(r); }
    let mut constraints = Subsets { edges: BTreeMap::new(), rows: BTreeMap::new() };
    for (a, b) in crate::loan_flow::anywhere(&input.subset_base) {
        constraints.edges.entry(a.index()).or_default().push(b.index());
    }

    let mut ids = BTreeMap::new();
    for (n, step) in steps.iter().enumerate() {
        let point = table.start_index(g.at(n));
        let contents = full.origin_contains_loan_at.get(&point);
        let mut kept = BTreeMap::new();
        let liveness = [
            (full.var_drop_live_on_entry.get(&point), &by_drop, true),
            (full.var_live_on_entry.get(&point), &by_use, false),
        ];
        for (live, origins, for_drop) in liveness {
            let (Some(live), Some(contents)) = (live, contents) else { continue };
            for &local in live {
                let Some(regions) = origins.get(&local) else { continue };
                for region in regions {
                    if let Some(ids) = contents.get(region) {
                        for id in ids {
                            let loan = id.index();
                            if loans[loan].how.is_some() && (!loans[loan].tracked || flow.borrows[n].iter().any(|b| b.id == loan)) {
                                kept.insert((loan, local.index()), (for_drop,region.index()));
                            }
                        }
                    }
                }
            }
        }
        // Rustc's NLL subtyping constraints survive reassignment.
        // In particular, exchanging two &mut values can tie their
        // regions together but leave a value live in only one of them.
        // Account for loans in force with no live value carrier. The
        // proof is an outlives chain to an origin live at this point.
        let mut tied=BTreeMap::new();
        for force in &flow.borrows[n] {
            let loan=force.id;
            if loans[loan].how.is_none() || kept.range((loan,0)..=(loan,usize::MAX)).next().is_some() {continue}
            let reaches=constraints.from(loans[loan].region);
            for (live,origins,for_drop) in liveness {
                for &local in live.into_iter().flatten() {
                    let Some(regions)=origins.get(&local) else {continue};
                    if let Some(r)=regions.iter().find(|r|reaches.contains_key(&r.index())) {
                        tied.insert((loan,local.index()),(for_drop,r.index()));
                    }
                }
            }
        }
        let mut proof=|((loan, by), (for_drop,region)):((usize,usize),(bool,usize))| {
            let chain = *ids.entry((loan,region)).or_insert_with(|| {
                let id = rel.chains.len();
                rel.chains.push(constraints.chain(&loans[loan],region));
                id
            });
            Kept { loan, by, for_drop, chain }
        };
        rel.kept[n]=kept.into_iter().map(&mut proof).collect();
        rel.tied[n]=tied.into_iter().map(proof).collect();
        if let Some(dst) = step.dest() {
            let var = &places.vars[dst];
            // Ask only about the inputs to this instruction. Constraints
            // from another assignment into the same lifetime are not an
            // input to this one.
            let mut incoming = BTreeSet::new();
            for k in &rel.kept[n] {
                if step.inputs().any(|u| places.vars[u.slot].root() == k.by) {
                    let reaches = constraints.from(loans[k.loan].region);
                    if var.ty.regions.iter().any(|r| reaches.contains_key(r)) { incoming.insert(k.loan); }
                }
            }
            incoming.extend(step.constant);
            incoming.extend(step.loan.filter(|&l| loans[l].how.is_some()));
            rel.assigned[n] = incoming.into_iter().collect();
        }
        if step.form == Form::Return {
            rel.returned.extend(rel.kept[n].iter().filter(|k| k.by == 0).map(|k| k.loan));
        }
    }
    for (n, node) in g.nodes.iter().enumerate() {
        let mut here: BTreeSet<_> = flow.borrows[n].iter().map(|b| b.id).collect();
        here.extend(rel.kept[n].iter().map(|k| k.loan));
        here.extend(steps[n].loan);
        here.extend(steps[n].constant);
        if n == 0 { here.extend(loans.iter().filter(|l| l.source == Source::Parameter).map(|l| l.id)); }
        for id in here {
            
            let over = |&e: &Way| if loans[id].tracked {
                !flow.along[e].iter().any(|b| b.id == id)
            } else {
                !rel.kept[g.edges[e].to].iter().any(|k| k.loan == id)
            };
            let certain = node.after.iter().all(over);
            let last: Vec<_> = rel.holders(n, id).collect();
            let mut record = |edge| rel.ends.push(Release { loan: id, at: n, edge, certain, last: last.clone() });
            if node.after.is_empty() {
                if !rel.returned.contains(&id) { record(None); }
            } else {
                for &e in &node.after { if over(&e) { record(Some(e)); } }
            }
        }
    }
    rel
}
