//! For a line, distinguish a specific loan from the restriction it
//! contributes to. A later loan can keep up the same restriction.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Must(Option<BTreeSet<usize>>);

/// A loan may be in force at a join without having been made on every
/// path. Meet the predecessors, intersect with rustc's live loans and
/// generate just the loan made here. None is the unvisited top element.
pub(super) fn certain(g: &Graph, flow: &Flow, steps: &[Step]) -> Vec<Rc<Must>> {
    g.solve(Direction::Forward,Must(Some(BTreeSet::new())),
        |a,b| if let Some(b) = &b.0 {
            if let Some(a) = &mut a.0 { a.retain(|l| b.contains(l)); }
            else { a.0 = Some(b.clone()); }
        },
        |n,out| {
            let alive = |id| flow.borrows[n].iter().any(|l| l.id == id);
            let made = steps[n].loan;
            if made.is_none() && out.0.as_ref().is_none_or(|s| s.iter().all(|&l| alive(l))) { return; }
            if let Some(ids) = &mut Rc::make_mut(out).0 {
                ids.retain(|&l| alive(l));
                ids.extend(made);
            }
        })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Interval {
    pub state: State,
    restriction: Option<Restriction>,
    pub may: bool,
    pub until: Option<usize>,
    pub until_new: bool,
    /// The binding, as distinct from its present value, still has
    /// a use. A reassignment is also a use of the binding.
    pub needed: bool,
}

/// Several loans can impose the same restriction. They can share
/// holders and an end date only for the very same borrowed place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
struct Restriction { place:Slot, mode:Mode }

impl Restriction {
    fn of(t:&Table,l:&Limit) -> Self {
        Self {place:t.borrows[l.loan].place,mode:l.mode}
    }
}

impl Interval {
    pub fn mode(&self) -> Option<Mode> {self.restriction.map(|r|r.mode)}
    pub fn group<'a>(&'a self,t:&'a Table) -> impl Iterator<Item=&'a Limit> {
        self.state.limits.iter().filter(|l| Some(Restriction::of(t,l))==self.restriction)
    }
}

/// A second, more specific borrow can change the restriction
/// selected for display without ending the one displayed earlier.
/// Track the last row of *each* restriction still in force.
/// A missing key means unseen. None means no common last row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Future {
    last:BTreeMap<Restriction,Option<usize>>,
    assigned:bool,
    store:bool,
}
impl Future {
    fn meet(&mut self,other:&Self) {
        self.store|=other.store;
        self.assigned&=other.assigned;
        for (&limit,&row) in &other.last {
            let here=self.last.entry(limit).or_insert(row);
            if *here!=row {*here=None;}
        }
    }
}

impl State {
    fn restriction(&self, t:&Table, slot:Slot) -> Option<Restriction> {
        self.limits.iter().map(|l|Restriction::of(t,l)).max_by_key(|r| {
            let rank=match r.mode {
                Mode::Fixed=>0, Mode::Reserved=>1, Mode::Shared=>2, Mode::Exclusive=>3,
            };
            (rank,r.place==slot,std::cmp::Reverse(r.place))
        })
    }
}

impl Table {
    /// The state just before a statement. A point with several
    /// predecessors has rustc's *joined* answer. In particular this
    /// is not the state of an arbitrary one of its incoming edges.
    pub fn interval<'a>(&self, slot: Slot, at: At, on: &'a [Interval]) -> std::borrow::Cow<'a,Interval> {
        let n=at.point(&self.graph);
        let included=match at {
            At::Along(e)=>return std::borrow::Cow::Borrowed(&on[e]),
            At::Before(_)=>None,
            At::Entering(id,_)=>Some(&self.source.ops.cuts[id.0].ways),
        };
        let before=self.graph.nodes[n].before.iter().filter(|e|included.is_none_or(|set|set.contains(e)));
        let state=self.state(slot,at);
        let restriction=state.restriction(self,slot);
        let may=restriction.is_some() && !state.limits.iter().any(|l| Some(Restriction::of(self,l))==restriction &&
            before.clone().all(|&e| self.limits.certain[self.graph.edges[e].from].0.as_ref()
                .is_some_and(|s|s.contains(&l.loan))));
        let until=before.clone().filter(|&&e|on[e].restriction==restriction).map(|&e|on[e].until)
            .reduce(|a,b|if a==b {a} else {None}).flatten();
        let until_new=!state.value.whole() && before.clone().any(|&e|on[e].until_new);
        let needed=before.clone().any(|&e|on[e].needed);
        std::borrow::Cow::Owned(Interval { state,restriction,may,until,until_new,needed })
    }

    /// One answer per edge. Compute the next assignment and the common
    /// last row of a restriction in one backward pass for the whole place.
    pub fn intervals(&self, slot: Slot) -> Vec<Interval> {
        let g = &self.graph;
        let mut intervals: Vec<_> = g.edges.iter().enumerate().map(|(e,edge)| {
            let state = self.state(slot, At::Along(e));
            let restriction = state.restriction(self,slot);
            let must = self.limits.certain[edge.from].0.as_ref();
            let may = restriction.is_some() && !state.limits.iter().any(|l|
                Some(Restriction::of(self,l))==restriction && must.is_some_and(|s| s.contains(&l.loan)));
            Interval { state, restriction, may, until:None, until_new:false,needed:false }
        }).collect();
        let v = &self.vars[slot];
        let future = g.solve(Direction::Backward,Future::default(),
            Future::meet,
            |n,out| {
                let step = &self.steps[n];
                let mut a=Future {assigned:out.assigned,store:out.store,..Future::default()};
                if step.uses.iter().any(|u| matches!(u.op,Operation::Begin|Operation::Close) &&
                    self.vars[u.slot].key.contains(&v.key)) {
                    a.assigned = false;
                    a.store = false;
                }
                if step.dest().is_some_and(|s| self.vars[s].key.contains(&v.key)) &&
                    step.form!=Form::Diverge { a.assigned = true; a.store=true; }

                let node = &g.nodes[n];
                let here=|e:Way|intervals[e].state.limits.iter().map(|l|Restriction::of(self,l));
                for limit in node.before.iter().flat_map(|&e|here(e)) {
                    if !matches!(limit.mode,Mode::Exclusive|Mode::Shared) || a.last.contains_key(&limit) {continue}
                    let same=node.after.iter().filter(|&&e|here(e).any(|r|r==limit)).count();
                    let row=if node.after.is_empty() {
                        // A terminal instruction has no successor at
                        // which this permission has been restored.
                        None
                    } else if same==0 {
                        Some(self.source.limit_end(n))
                    } else if same!=node.after.len() || limit.mode==Mode::Shared &&
                        node.after.iter().any(|&e| {
                            let s=&intervals[e].state;
                            !s.readable || !s.direct_read_known
                        }) {
                        None
                    } else if let Some(&end)=out.last.get(&limit) {
                        end
                    } else {continue};
                    a.last.insert(limit,row);
                }
                if a != **out { *out = Rc::new(a); }
            });
        for (i,edge) in g.edges.iter().enumerate() {
            let future = &future[edge.to];
            let a = &mut intervals[i];
            a.needed = future.store || self.flow.live(slot,edge.to);
            a.until_new = !a.state.value.whole() && future.assigned;
            a.until=a.restriction.and_then(|r|future.last.get(&r).copied().flatten())
                .filter(|&row|self.source.ops.ahead(i,row));
        }
        intervals
    }
}
