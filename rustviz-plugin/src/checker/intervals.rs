//! For a line, distinguish a specific loan from the restriction it
//! contributes to. A later loan can keep up the same restriction.
use super::*;

#[derive(Clone,Debug,Default,PartialEq,Eq)]
pub(super) struct Must(Option<Proof>);

/// Single loan numbers which occur on every incoming way. A place
/// can also have a different loan on each way. Retain the individual
/// numbers in that proof so that losing one can revoke it.
#[derive(Clone,Debug,Default,PartialEq,Eq)]
struct Proof {
    single:BTreeSet<usize>,
    alternatives:BTreeMap<Slot,BTreeSet<usize>>,
}

impl Must {
    pub(super) fn contains(&self,id:usize)->bool {
        self.0.as_ref().is_some_and(|p|p.single.contains(&id))
    }
    fn meet(&mut self,other:&Self) {
        let Some(incoming)=&other.0 else {return};
        let Some(ours)=&mut self.0 else {*self=other.clone();return};
        ours.single.retain(|l|incoming.single.contains(l));
        ours.alternatives.retain(|p,ids| {
            let Some(more)=incoming.alternatives.get(p) else {return false};
            ids.extend(more);
            true
        });
    }
}

/// Intersect with rustc's live loans and generate just the loan made
/// here. None is the unvisited top element. Each component has to
/// survive until the use. A new loan is itself a sufficient proof.
pub(super) fn certain(g:&Graph,flow:&Flow,steps:&[Step],borrows:&[Borrow])->Vec<Rc<Must>> {
    let mut seen=BTreeSet::new();
    let repeated=borrows.iter().filter_map(|l|(!seen.insert(l.place)).then_some(l.place)).collect::<BTreeSet<_>>();
    g.solve(Direction::Forward,Must(Some(Proof::default())),Must::meet,|n,out| {
        let alive=|id:&usize|flow.borrows[n].iter().any(|l|l.id==*id);
        let made=steps[n].loan;
        if made.is_none() && out.0.as_ref().is_none_or(|proof|proof.single.iter().all(alive) &&
            proof.alternatives.values().all(|ids|ids.iter().all(alive))) {return;}
        if let Some(proof)=&mut Rc::make_mut(out).0 {
            proof.single.retain(alive);
            proof.alternatives.retain(|_,ids|ids.iter().all(alive));
            // Losing the newest loan does not undo a restriction
            // still imposed by a surviving earlier loan. Carry that
            // witness to the join before intersecting loan numbers.
            for &id in &proof.single {
                let place=borrows[id].place;
                if repeated.contains(&place) {
                    proof.alternatives.entry(place).or_insert_with(||BTreeSet::from([id]));
                }
            }
            if let Some(id)=made {
                proof.single.insert(id);
                let place=borrows[id].place;
                if repeated.contains(&place) {
                    proof.alternatives.insert(place,BTreeSet::from([id]));
                }
            }
        }
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Interval {
    pub state: State,
    restriction: Option<Restriction>,
    pub may: bool,
    finish: Option<Box<Finish>>,
    pub until_new: bool,
    /// This value is used again, or an empty binding is waiting
    /// for its initialization. Replacing an initialized reference
    /// does not read the value it currently holds.
    pub needed: bool,
    pub tenure: Tenure,
}

/// Is this value still available for a line? StorageLive and
/// StorageDead delimit storage, while liveness and invalidations
/// delimit the part of it where a loan holder can be used again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Tenure {
    Within,
    AfterUse,
    Spent,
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

/// The first restoration of a permission on each way out.
/// Each ID names both the point and the exact outgoing edge in
/// Relations.ends. Two arms can restore the same permission at
/// different points, even on different lines of the program.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Finish {
    pub releases:BTreeSet<usize>,
}

impl Finish {
    fn meet(a:&mut Option<Box<Self>>,b:&Option<Box<Self>>) {
        match (a.as_mut(),b) {
            (Some(x),Some(y))=>x.releases.extend(&y.releases),
            _=>*a=None,
        }
    }
}

impl Interval {
    pub fn finish(&self) -> Option<&Finish> { self.finish.as_deref() }

    pub fn mode(&self) -> Option<Mode> {self.restriction.map(|r|r.mode).or(self.state.shared.as_ref().map(|_|Mode::Shared))}
    pub fn group<'a>(&'a self,t:&'a Table) -> impl Iterator<Item=&'a Limit> {
        self.state.limits.iter().filter(|l| Some(Restriction::of(t,l))==self.restriction)
    }
}

/// A second, more specific borrow can change the restriction
/// selected for display without ending the one displayed earlier.
/// Track the exits of each restriction still in force. A missing
/// key means unseen. None means a restoration could not be proved
/// on every continuation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Future {
    last:BTreeMap<Restriction,Option<Box<Finish>>>,
    assigned:bool,
    store:bool,
    /// Some continuation invalidates a loan of this value before
    /// assigning another one. Backward propagation stops at its use.
    expires:bool,
}
impl Future {
    fn meet(&mut self,other:&Self) {
        self.store|=other.store;
        self.expires|=other.expires;
        self.assigned&=other.assigned;
        for (&limit,end) in &other.last {
            self.last.entry(limit).and_modify(|a|Finish::meet(a,end)).or_insert_with(||end.clone());
        }
    }
}

impl State {
    /// A moved field can leave its origin in the entry for a parent
    /// that still has other fields. A read of the parent is already
    /// refused for the move. There is no whole holder to expire.
    pub fn spent(&self) -> bool { self.value.whole() && !self.blocked.is_empty() }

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
    /// A release can be certain on every successor of this point
    /// while its issue belongs to just one incoming arm. Different
    /// issues can prove the same end only if the same restriction
    /// reaches the same holder and ends on this very edge.
    pub fn release_choice(&self,i:usize)->Option<rustviz_words::Fork> {
        let r=&self.relations.ends[i];
        let must=&self.limits.certain[r.at];
        if must.contains(r.loan) {return None}
        let loan=&self.borrows[r.loan];
        let reason=&self.limits.ends[i];
        let same=|&id:&usize| {
            let b=&self.borrows[id];
            loan.place==b.place && loan.how==b.how && loan.through==b.through &&
                self.limits.future[r.at].get(&id).is_some_and(|ends|ends.iter().any(|&j| {
                    let other=&self.relations.ends[j];
                    let why=&self.limits.ends[j];
                    other.at==r.at && other.edge==r.edge && other.certain==r.certain &&
                        reason.last==why.last && reason.drop==why.drop && reason.unused_after==why.unused_after
                }))
        };
        if must.0.as_ref().and_then(|p|p.alternatives.get(&loan.place))
            .is_some_and(|ids|ids.iter().all(same)) {return None;}
        if reason.checked_only {return self.loan_choice(At::Before(r.at),r.loan)}
        // A second use of the lender may have introduced a newer
        // restriction. Follow the equivalent issues ending here
        // together, even when that new restriction has gone away.
        let group=self.limits.future[r.at].keys().copied().filter(same).collect::<Vec<_>>();
        self.issue_choice(r.at,&group)
    }

    /// A single loan can be certain, or all its alternatives can
    /// establish exactly the same claim. A change of lender, mode
    /// or holder cannot be used as evidence for that second case.
    fn possible(&self,state:&State,restriction:Option<Restriction>,edges:impl Iterator<Item=Way>+Clone)->bool {
        let Some(r)=restriction else {return false};
        let group=state.limits.iter().filter(|l|Restriction::of(self,l)==r);
        let proof=|e:Way|self.limits.certain[self.graph.edges[e].from].0.as_ref();
        if group.clone().any(|l|edges.clone().all(|e|proof(e).is_some_and(|p|p.single.contains(&l.loan)))) {
            return false;
        }
        let Some(first)=group.clone().next() else {return true};
        if first.by.is_empty() || !group.clone().all(|l|l.by==first.by) {return true;}
        !edges.into_iter().all(|e|proof(e).is_some_and(|p|
            group.clone().any(|l|p.single.contains(&l.loan)) ||
            p.alternatives.get(&r.place).is_some_and(|ids|
                ids.iter().all(|&id|group.clone().any(|l|l.loan==id)))))
    }

    /// The state just before a statement. A point with several
    /// predecessors has rustc's *joined* answer. In particular this
    /// is not the state of an arbitrary one of its incoming edges.
    pub fn interval<'a>(&self, slot: Slot, at: At, on: &'a [Interval]) -> std::borrow::Cow<'a,Interval> {
        let n=self.graph.point(at);
        let included=match at {
            At::Along(e)=>return std::borrow::Cow::Borrowed(&on[e]),
            At::Before(_)=>None,
            At::Entering(id,_)=>Some(&self.source.ops.cuts[id.0].ways),
        };
        let before=self.graph.nodes[n].before.iter().filter(|e|included.is_none_or(|set|set.contains(e)));
        let slot=self.evaluation(slot,at);
        let state=self.state(slot,at);
        let restriction=state.restriction(self,slot);
        let may=self.possible(&state,restriction,before.clone().copied());
        let finish=before.clone().filter(|&&e|on[e].restriction==restriction).map(|&e|on[e].finish.clone())
            .reduce(|mut a,b| {Finish::meet(&mut a,&b);a}).flatten();
        let until_new=!state.value.whole() && before.clone().any(|&e|on[e].until_new);
        let needed=before.clone().any(|&e|on[e].needed);
        let tenure=if state.spent() {Tenure::Spent}
            else if before.clone().any(|&e|on[e].tenure==Tenure::Within) {Tenure::Within}
            else if before.clone().any(|&e|on[e].tenure==Tenure::Spent) {Tenure::Spent}
            else if before.clone().next().is_none() {Tenure::Within} else {Tenure::AfterUse};
        std::borrow::Cow::Owned(Interval { state,restriction,may,finish,until_new,needed,tenure })
    }

    /// The enclosing place whose tenure bounds a projected field's tenure.
    /// Captures inside a closure body and static items are their own roots.
    fn enclosing_owner(&self, slot: Slot) -> Option<Slot> {
        let v = &self.vars[slot];
        if v.captured == Some(slot) || v.static_item() || v.storage == Storage::Indirect {
            return None;
        }
        v.parent
    }

    pub fn live(&self,slot:Slot,n:Point)->bool {
        self.flow.local_live(slot,n) && !self.relations.cleanup_only.contains(&(n,slot))
    }

    /// Which instance of a repeated source binding has storage on
    /// this way? The name and the column stay the same throughout.
    pub fn evaluation(&self,slot:Slot,at:At)->Slot {
        self.source.evaluations.get(&slot).and_then(|others|
            others.iter().copied().find(|&s|self.flow.certainty(&self.graph,s,at).stored)).unwrap_or(slot)
    }

    pub fn column_intervals(&self, slot:Slot)->Vec<Interval> {
        let mut base=self.intervals(slot);
        if let Some(others)=self.source.evaluations.get(&slot) {
            for &other in others {
                for (here,there) in base.iter_mut().zip(self.intervals(other)) {
                    if there.state.value.stored {
                        assert!(!here.state.value.stored);
                        *here=there;
                    }
                }
            }
        }
        base
    }

    /// One answer per edge. Find both the next assignment and the first
    /// releases in one backward pass for the whole place.
    pub fn intervals(&self, slot: Slot) -> Vec<Interval> {
        let g = &self.graph;
        let mut intervals: Vec<_> = (0..g.edges.len()).map(|e| {
            let state = self.state(slot, At::Along(e));
            let restriction = state.restriction(self,slot);
            let may=self.possible(&state,restriction,std::iter::once(e));
            Interval { state, restriction, may, finish:None, until_new:false,needed:false,tenure:Tenure::Within }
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
                // Before a join, the arm whose own loan survived must
                // also stop if a read *at the join* would be rejected.
                // StorageDead can be that very join. It has no outgoing
                // edge still carrying the loan.
                if !self.live(slot,n) {
                    let incoming=node.before.iter().any(|&e|intervals[e].state.spent());
                    let reset=step.uses.iter().any(|u|
                        matches!(u.op,Operation::Begin|Operation::Close|Operation::Store|Operation::Move)
                        && self.vars[u.slot].key.contains(&v.key));
                    a.expires=incoming || !reset &&
                        (out.expires || node.after.iter().any(|&e|intervals[e].state.spent()));
                }
                let here=|e:Way|intervals[e].state.limits.iter().map(|l|Restriction::of(self,l));
                for limit in node.before.iter().flat_map(|&e|here(e)) {
                    if !matches!(limit.mode,Mode::Exclusive|Mode::Shared) || a.last.contains_key(&limit) {continue}
                    let same=node.after.iter().filter(|&&e|here(e).any(|r|r==limit)).count();
                    let finish=if node.after.is_empty() {
                        // A terminal instruction has no successor at
                        // which this permission has been restored.
                        None
                    } else if same==0 {
                        // The edge itself must lose a live loan of
                        // this place and mode. A terminal or a change
                        // of display priority supplies no such witness.
                        let mut releases=BTreeSet::new();
                        let mut ways=BTreeSet::new();
                        for &incoming in &node.before {
                            for l in &intervals[incoming].state.limits {
                                if Restriction::of(self,l)!=limit {continue;}
                                if let Some(ends)=self.limits.future[n].get(&l.loan) {
                                    for &i in ends {
                                        let r=&self.relations.ends[i];
                                        if let Some(e)=r.edge.filter(|_|r.at==n) {
                                            ways.insert(e);
                                            releases.insert(i);
                                        }
                                    }
                                }
                            }
                        }
                        node.after.iter().all(|e|ways.contains(e)).then(||
                            Box::new(Finish {releases}))
                    } else if same!=node.after.len() || limit.mode==Mode::Shared &&
                        node.after.iter().any(|&e| !intervals[e].state.readable) {
                        None
                    } else if let Some(end)=out.last.get(&limit) {
                        end.clone()
                    } else {continue};
                    a.last.insert(limit,finish);
                }
                if a != **out { *out = Rc::new(a); }
            });
        // Caller-supplied storage exists even if no operation in the
        // body needs to read it. Without any use there is no last use
        // after which to retire this parameter's line.
        let incoming=v.storage==Storage::Argument && v.parent.is_none() &&
            self.routes.uses[slot].inputs.is_empty() && self.routes.uses[slot].stores.is_empty();
        // A join with a spent incoming edge is itself spent, even if the
        // other arm never stored a tracked reference in `history.references`.
        let spent_join: Vec<bool> = g.nodes.iter().map(|node| {
            node.before.len() > 1 && node.before.iter().any(|&e| intervals[e].state.spent())
        }).collect();
        for (i,edge) in g.edges.iter().enumerate() {
            let future = &future[edge.to];
            let a = &mut intervals[i];
            let live=self.live(slot,edge.to);
            // A live reborrow is a use of the lender even where
            // MaybeLiveLocals has no further read of its MIR local.
            let in_use = incoming || live || a.state.guard.is_some() || !a.state.limits.is_empty();
            a.needed = in_use || future.store && !a.state.value.whole();
            a.tenure=if a.state.spent() ||
                (a.state.value.whole() &&
                    (spent_join[edge.to] || !in_use && future.expires && !a.state.carries.is_empty())) {
                Tenure::Spent
            } else if !a.needed && v.ty.reference.is_some() { Tenure::AfterUse }
            else { Tenure::Within };
            a.until_new = !a.state.value.whole() && future.assigned;
            a.finish=a.restriction.and_then(|r|future.last.get(&r)?.as_ref()).cloned();
        }
        // A projected field cannot outlive an enclosing reference's last
        // use or an enclosing borrow-carrying holder's invalidation.
        if let Some(parent) = self.enclosing_owner(slot) {
            let outer = self.intervals(parent);
            for (a, p) in intervals.iter_mut().zip(&outer) {
                if a.tenure == Tenure::Within {
                    match p.tenure {
                        Tenure::Spent => a.tenure = Tenure::Spent,
                        Tenure::AfterUse if a.mode().is_none() => a.tenure = Tenure::AfterUse,
                        _ => {}
                    }
                }
            }
        }
        intervals
    }
}
