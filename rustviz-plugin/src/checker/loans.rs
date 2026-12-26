//! Which live origin keeps a loan. NLL is authoritative for restrictions.
//! The borrow in force is never inferred from the holder's reference type.
//! Polonius input also tells us what would invalidate a loan if a new use
//! extended it beyond its present end.
use super::*;
use super::origins::Origin;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Kept {
    pub loan: usize,
    pub by: Slot,
    pub for_drop: bool,
    pub chain: usize,
    /// A store or a lifetime equal to a carrier can make the
    /// address ambiguous. A shorter lifetime only keeps it live.
    pub possible_target: bool,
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
    /// MaybeLiveLocals still includes the owner for cleanup. At
    /// this point there is no read of the owner and its destructor
    /// does not require the lifetime of this reference field.
    pub cleanup_only:BTreeSet<(Point,Slot)>,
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
    /// The call signature ties this loan to the result through
    /// an argument on every way to the call.
    pub coupled: BTreeSet<(Point,usize)>,
    /// Locals whose type contains an origin reachable from this tracked
    /// loan's origin in rustc's outlives constraints.
    pub loan_holders: Vec<Vec<Local>>,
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
    /// Absence here means rustc gives this edge at every point.
    sites: BTreeMap<(usize,usize),Vec<Point>>,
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

    /// Global outlives constraints suffice for the type of a result.
    /// A current holder also needs a connection already established
    /// on a way into this point. Otherwise a later assignment to a
    /// different variable can name it as a holder before the transfer.
    fn connects(&mut self, start:usize, end:usize, prior:impl Fn(Point)->bool) -> bool {
        if start==end {return true;}
        if !self.from(start).contains_key(&end) {return false;}
        let mut todo=vec![start];
        let mut seen=BTreeSet::from([start]);
        while let Some(a)=todo.pop() {
            budget::Work::Holds.charge(1);
            for &b in self.edges.get(&a).into_iter().flatten() {
                if seen.contains(&b) {continue;}
                if let Some(sites)=self.sites.get(&(a,b)) {
                    if !sites.iter().copied().any(&prior) {continue;}
                }
                if b==end {return true;}
                seen.insert(b);
                todo.push(b);
            }
        }
        false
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
        assigned: vec![vec![]; size], loan_holders: vec![vec![]; loans.len()], ..Default::default() };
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
    } else { Rc::new(super::origins::with_labels(input, &labels)) };
    for &(point, id) in &input.loan_invalidated_at {
        if let Some(n) = g.id(table.to_location(point)) { rel.invalidates[n].push(id.index()); }
    }
    for &(id, point) in &input.loan_killed_at {
        if let Some(n) = g.id(table.to_location(point)) { rel.kills[n].push(id.index()); }
    }
    let uses=origins::Uses::new(input);
    let mut constraints = Subsets { edges: BTreeMap::new(), rows: BTreeMap::new(),sites:BTreeMap::new() };
    for (a,b,at) in origins::constraints(input) {
        let pair=(a.index(),b.index());
        if let Some(p)=at {
            // The graph may exclude every site of a local constraint.
            // An empty list of sites then makes it unavailable.
            let site=g.id(table.to_location(p));
            match constraints.sites.entry(pair) {
                std::collections::btree_map::Entry::Occupied(mut e) => {e.get_mut().extend(site);continue;}
                std::collections::btree_map::Entry::Vacant(e) => {e.insert(site.into_iter().collect());}
            }
        }
        constraints.edges.entry(pair.0).or_default().push(pair.1);
    }

    // Outlives edges are directional. In particular a variable that
    // *will* receive a loan is not a holder before the assignment.
    // Two origins in one rustc constraint component, on the other
    // hand, are required to have the same lifetime.
    let sccs=raw.region_inference_context.constraint_sccs();
    let class=|r|sccs.scc(Origin::from_usize(r).into());
    for loan in loans {
        if !loan.tracked || loan.how.is_none() { continue; }
        let reaches = constraints.from(loan.region);
        let mut holders = BTreeSet::new();
        for &(local, origin) in &input.use_of_var_derefs_origin {
            if reaches.contains_key(&origin.index()) {
                holders.insert(local);
            }
        }
        rel.loan_holders[loan.id] = holders.into_iter().collect();
    }
    // Rustc's local liveness includes Drop of a struct with a String
    // field. Polonius distinguishes a later read of that struct from
    // the specific lifetimes needed to destroy it.
    let fields=places.vars.iter().enumerate().filter_map(|(slot,v)| {
        (v.field && v.ty.reference.is_some() && places.vars[v.root()].ty.needs_drop)
            .then_some((slot,v.key.local))
    }).collect::<Vec<_>>();
    let dom=raw.body.basic_blocks.dominators();
    let mut ids = BTreeMap::new();
    for (n, step) in steps.iter().enumerate() {
        let point = table.start_index(g.at(n));
        let live=full.live(point,&uses).collect::<Vec<_>>();
        for &(s,local) in &fields {
            if !flow.local_live(s,n) || full.var_live_on_entry.get(&point)
                .is_some_and(|ls|ls.binary_search(&local).is_ok()) {continue;}
            // Substituting a field type can introduce a different
            // region variable. Require the absence of any live drop
            // origin of this owner, independent of its numbering.
            if !live.iter().any(|u|u.slot==local.index() && u.for_drop) {
                rel.cleanup_only.insert((n,s));
            }
        }
        let mut kept=BTreeMap::new();
        let mut carriers=BTreeMap::<usize,BTreeSet<_>>::new();
        for use_of in &live {
            for loan in use_of.contains() {
                let issued=&loans[loan];
                if issued.how.is_some() && (!issued.tracked || flow.borrows[n].iter().any(|b|b.id==loan)) {
                    carriers.entry(loan).or_default().insert(use_of.region);
                    kept.insert((loan,use_of.slot),(use_of.for_drop,use_of.region,true));
                }
            }
        }
        // A loan can have both a live carrier and a different binding
        // that keeps it in force by an outlives constraint. Query the
        // pair (loan, binding), never stop after finding one carrier.
        let preceding=std::cell::OnceCell::new();
        let prior=|p:Point|preceding.get_or_init(|| {
            let mut seen=vec![false;size];
            let from=g.nodes[n].before.iter().map(|&e|g.edges[e].from);
            g.visit(from,Direction::Backward,true,|p| {seen[p]=true;true});
            seen
        })[p];
        let mut tied=BTreeMap::new();
        for force in &flow.borrows[n] {
            let loan=force.id;
            if loans[loan].how.is_none() {continue}
            for u in &live {
                let key=(loan,u.slot);
                if kept.contains_key(&key) ||
                    !constraints.from(loans[loan].region).contains_key(&u.region) {continue}
                // After a reassignment a surviving reborrow keeps
                // the old loan. A later use of the reassigned binding
                // cannot reach it through that reborrow. In the other
                // direction the old reborrow can keep the new loan.
                let carried=carriers.get(&loan);
                let connected=match carried {
                    Some(set)=>set.iter().any(|&r|constraints.connects(r,u.region,prior)),
                    None=>constraints.connects(loans[loan].region,u.region,prior),
                };
                if !connected {continue;}
                let same=carried.is_some_and(|set|set.iter().any(|&r|class(r)==class(u.region)
                    && constraints.connects(u.region,r,prior)));
                tied.insert(key,(u.for_drop,u.region,same));
            }
        }
        let mut proof=|((loan, by), (for_drop,region,possible_target)):((usize,usize),(bool,usize,bool))| {
            let chain = *ids.entry((loan,region)).or_insert_with(|| {
                let id = rel.chains.len();
                rel.chains.push(constraints.chain(&loans[loan],region));
                id
            });
            Kept { loan, by, for_drop, chain, possible_target }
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
                    let loan=&loans[k.loan];
                    let reaches=constraints.from(loan.region);
                    if !var.ty.regions.iter().any(|r| reaches.contains_key(r)) {continue;}
                    incoming.insert(k.loan);
                    // A signature can require an earlier lender through
                    // an indirect write even if the address is unknown.
                    // Each local link must already hold on every path.
                    if step.call.is_some() && loan.tracked {
                        let input=rel.chains[k.chain].region;
                        let here=|p|g.at(p).dominates(g.at(n),dom);
                        if loan.made.dominates(g.at(n),dom) &&
                            constraints.connects(loan.region,input,here) &&
                            var.ty.regions.iter().any(|&r|constraints.connects(input,r,here)) {
                            rel.coupled.insert((n,k.loan));
                        }
                    }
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
