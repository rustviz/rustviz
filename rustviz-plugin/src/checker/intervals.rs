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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Last {
    #[default] Unknown, Row(Restriction,usize), Split,
}
impl Last {
    fn meet(self, b: Self) -> Self {
        match (self,b) {
            (Self::Unknown,r) | (r,Self::Unknown) => r,
            (a,b) if a==b => a,
            _ => Self::Split,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Future {
    last: Last,
    assigned: bool,
    store: bool,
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
            |a,b| { a.store |= b.store; a.assigned &= b.assigned; a.last = a.last.meet(b.last); },
            |n,out| {
                let step = &self.steps[n];
                let mut a = **out;
                if step.uses.iter().any(|u| matches!(u.op,Operation::Begin|Operation::Close) &&
                    self.vars[u.slot].key.contains(&v.key)) {
                    a.assigned = false;
                    a.store = false;
                }
                if step.dest().is_some_and(|s| self.vars[s].key.contains(&v.key)) &&
                    step.form!=Form::Diverge { a.assigned = true; a.store=true; }

                let node = &g.nodes[n];
                let mut incoming = node.before.iter().map(|&e| intervals[e].restriction);
                let first = incoming.next().flatten();
                let restriction = if incoming.any(|m| m!=first) {
                    self.state(slot,At::Before(n)).restriction(self,slot)
                } else { first };
                if let Some(limit)=restriction {
                    let same = node.after.iter().filter(|&&e| intervals[e].restriction==restriction).count();
                    if same==0 {
                        a.last = Last::Row(limit,self.source.limit_end(n));
                    } else if same!=node.after.len() ||
                        node.after.iter().any(|&e| limit.mode==Mode::Shared &&
                            (!intervals[e].state.readable || !intervals[e].state.direct_read_known)) {
                        a.last = Last::Split;
                    }
                } else {a.last=Last::Split;}
                if a != **out { *out = Rc::new(a); }
            });
        for (i,edge) in g.edges.iter().enumerate() {
            let future = &future[edge.to];
            let a = &mut intervals[i];
            a.needed = future.store || self.flow.live(slot,edge.to);
            a.until_new = !a.state.value.whole() && future.assigned;
            if let Last::Row(limit,row) = future.last {
                if a.restriction==Some(limit) && self.source.ops.ahead(i,row) { a.until = Some(row); }
            }
        }
        intervals
    }
}
