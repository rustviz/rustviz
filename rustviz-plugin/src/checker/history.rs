//! Reaching reference stores. Two fields with the same lifetime may
//! contain different references. Overwriting one replaces its reference
//! even if the type of the whole struct still requires the old lifetime.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Stored {
    /// An aggregate may have fields the program never projects.
    pub in_place: PlaceId,
    pub loan: usize,
    /// Exact address known from a Ref operand. A constraint tying two
    /// lifetimes, e.g. through a function signature, isn't an address.
    pub points_to: Option<Slot>,
    /// The issued reference (or the whole result of an opaque call).
    /// Additional region constraints are not competing addresses.
    pub definition: bool,
    /// A single opaque result can carry several input lifetimes.
    /// Joining two stores is different, even with the same type.
    pub call: Option<Point>,
    /// A use here would extend the lifetime past this invalidation.
    pub invalidated: Option<Point>,
    /// After this point, accesses to the lender's old MIR path cannot
    /// conflict with the reference anymore (loan_killed_at).
    pub detached: bool,
    /// The reference is still a value, but its original name can
    /// describe another address after a write through a loop.
    pub current: bool,
}

/// Group reaching definitions by local in copy-on-write pages. Each
/// point can have its own history without copying the thousands of
/// unrelated definitions that can reach it through a macro expansion.
type Page<T> = BTreeMap<Local,Rc<BTreeSet<T>>>;
#[derive(Clone, PartialEq, Eq)]
struct ByLocal<T>(BTreeMap<usize, Rc<Page<T>>>);
impl<T> Default for ByLocal<T> { fn default() -> Self { Self(BTreeMap::new()) } }
fn page(l: Local) -> usize { l.index()/64 }

impl<T: Ord + Clone> ByLocal<T> {
    fn get(&self, l: Local) -> Option<&BTreeSet<T>> {
        self.0.get(&page(l))?.get(&l).map(|v| &**v)
    }
    fn write(&mut self, l: Local) -> &mut BTreeSet<T> {
        Rc::make_mut(Rc::make_mut(self.0.entry(page(l)).or_default()).entry(l).or_default())
    }
    fn join(&mut self, other: &Self) {
        for (&i,p) in &other.0 {
            let q = self.0.entry(i).or_insert_with(||p.clone());
            if Rc::ptr_eq(p,q) { continue; }
            for (&l,vs) in &**p {
                let t = Rc::make_mut(q).entry(l).or_insert_with(||vs.clone());
                if !Rc::ptr_eq(t,vs) { Rc::make_mut(t).extend(vs.iter().cloned()); }
            }
        }
    }
    fn remove(&mut self, l: Local, test: impl Fn(&T)->bool) {
        if !self.get(l).is_some_and(|vs| vs.iter().any(&test)) { return; }
        let vs = self.write(l);
        vs.retain(|v| !test(v));
        if vs.is_empty() {
            let q = Rc::make_mut(self.0.get_mut(&page(l)).unwrap());
            q.remove(&l);
            if q.is_empty() { self.0.remove(&page(l)); }
        }
    }
    fn entries(&self) -> impl Iterator<Item=&T> {
        self.0.values().flat_map(|q| q.values().flat_map(|v| v.iter()))
    }
}

/// Evidence common to every incoming way for a stored reference.
/// A copy can cross a join long after the choice of lender. Preserve
/// the precise input to that copy for the two-way proof in dataflow.
#[derive(Clone, PartialEq, Eq)]
enum Presence {
    /// The whole storage carries the lifetime, e.g. a call result.
    Whole,
    /// At least one field carries it, possibly a different field on
    /// another path. A write to a field requires checking this again.
    Part,
    Input(Point,PlaceId),
}

impl Presence {
    fn known(&self)->bool {!matches!(self,Self::Input(..))}

    fn intersect(&mut self,other:&Self)->bool {
        if self==other {return true}
        if self.known() && other.known() {
            *self=Self::Part;
            return true
        }
        false
    }
}
type Origins=BTreeMap<(PlaceId,Slot),Presence>;

/// A lender of a field is a lender of the enclosing value. Record this
/// before intersecting at joins: two arms may exchange the fields without
/// changing which lenders the whole needs. A dereference is not a field.
fn require(set:&mut Origins,mut dst:PlaceId,s:Slot,mut proof:Presence) {
    loop {
        set.insert((dst.clone(),s),proof);
        proof=Presence::Part;
        if matches!(dst.projection.pop(),None|Some(Part::Deref)) {break}
    }
}

#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) struct History {
    references: ByLocal<Stored>,
    /// References issued through the current value of each local.
    /// This also covers loans that rustc tracks only in the type of
    /// an opaque collection or a call result.
    through: ByLocal<usize>,
    /// Tracked loans constrained to outlive an origin in each local's
    /// type that have reached this point without being killed or
    /// severed by a whole redefinition of the local.
    reaching: ByLocal<usize>,
    /// Invalidation points `(loan, at)` reached while `loan` was in
    /// `reaching[local]`, before any subsequent whole redefinition.
    region_blocked: ByLocal<(usize, Point)>,
    /// Which named origins reach the same storage on *every* incoming
    /// way. A union of reaching stores cannot distinguish Some(&x) from
    /// a choice between Some(&x) and None. None here is unvisited top.
    origins: Option<Rc<Origins>>,
}

impl History {
    fn join(&mut self, other: &Self) {
        self.references.join(&other.references);
        self.through.join(&other.through);
        self.reaching.join(&other.reaching);
        self.region_blocked.join(&other.region_blocked);
        if let Some(incoming)=&other.origins {
            if let Some(ours)=&mut self.origins {
                if !Rc::ptr_eq(ours,incoming) && !ours.is_empty() {
                    Rc::make_mut(ours).retain(|pair,proof|incoming.get(pair).is_some_and(|p|proof.intersect(p)));
                }
            } else {self.origins=other.origins.clone();}
        }
    }

    pub(super) fn required(&self, holder:&PlaceId, lender:Slot)->bool {
        self.origins.as_ref().is_some_and(|set|
            set.iter().any(|((key,s),v)|*s==lender && holder.contains(key) && v.known()))
    }

    pub(super) fn prior(&self,holder:&PlaceId,lender:Slot)->Option<(Point,&PlaceId)> {
        self.origins.as_ref()?.iter().find_map(|((key,s),v)| match v {
            Presence::Input(n,src) if *s==lender && holder.contains(key)=>Some((*n,src)),
            _=>None,
        })
    }

    fn carries(&self, src:&PlaceId, lender:Slot, loan:usize)->bool {
        let Some(origins)=&self.origins else {return false};
        if origins.is_empty() {return false}
        if self.required(src,lender) {return true}
        self.references.get(src.local).into_iter().flatten().any(|old| {
            if old.loan!=loan || !old.current || old.invalidated.is_some() {return false}
            // An opaque call has a region on the result as a whole.
            // Project it only if rustc ties this particular store to
            // the same incoming loan. Never infer a pointee from it.
            old.call.is_some() && old.in_place.contains(src) &&
                origins.get(&(old.in_place.clone(),lender))==Some(&Presence::Whole)
        })
    }

    pub fn contents<'a>(&'a self, key: &'a PlaceId) -> impl Iterator<Item=&'a Stored> {
        self.references.get(key.local).into_iter().flatten().filter(move |s| key.contains(&s.in_place))
    }

    pub fn region_blocked(&self, local: Local) -> impl Iterator<Item=(usize, Point)> + '_ {
        self.region_blocked.get(local).into_iter().flatten().copied()
    }

    pub fn target(&self, key: &PlaceId) -> Option<Slot> {
        // Every reaching definition has to agree. An invalidated or
        // unknown address is still an alternative, including a parameter
        // at the first entry to a loop.
        let mut ts = self.contents(key).filter(|s| &s.in_place == key && s.definition)
            .map(|s| s.points_to.filter(|_| s.invalidated.is_none()));
        let first = ts.next()??;
        ts.all(|other| other == Some(first)).then_some(first)
    }

    fn add_origins(&mut self,entries:Origins) {
        if entries.is_empty() {return}
        if let Some(set)=&mut self.origins {Rc::make_mut(set).extend(entries);}
    }

    fn clear(&mut self, key: &PlaceId) {
        self.references.remove(key.local, |r| key.contains(&r.in_place));
        if let Some(set)=&mut self.origins {
            let changed=|(k,_):&(PlaceId,Slot),p:&Presence|key.contains(k) ||
                *p==Presence::Part && k.contains(key) &&
                !key.projection[k.projection.len()..].contains(&Part::Deref);
            if set.iter().any(|(k,p)|changed(k,p)) {
                Rc::make_mut(set).retain(|k,p|!changed(k,p));
            }
        }
    }

    fn change(h: &mut Rc<Self>, test: impl Fn(&Stored)->bool, change: impl Fn(&mut Stored)) {
        let affected: Vec<_> = h.references.entries().filter(|s| test(s)).cloned().collect();
        for mut r in affected {
            let vs = Rc::make_mut(h).references.write(r.in_place.local);
            vs.remove(&r);
            change(&mut r);
            vs.insert(r);
        }
    }
}

pub(crate) struct Reaching {
    entered: Vec<Rc<History>>,
    left: Vec<Rc<History>>,
    joined:BTreeMap<GapId,History>,
}
impl Reaching {
    pub(super) fn after(&self,n:Point)->&History {&self.left[n]}

    pub fn get(&self, graph: &Graph, at: At) -> &History {
        match at {
            At::Before(n) => &self.entered[n],
            At::Entering(id,_)=>&self.joined[&id],
            At::Along(e) => &self.left[graph.edges[e].from],
        }
    }
}

struct Transfers<'a> {
    graph: &'a Graph,
    vars: &'a [Variable],
    slots: BTreeMap<&'a PlaceId, Slot>,
    steps: &'a [Step],
    loans: &'a [Borrow],
    flow: &'a Flow,
    rel: &'a Relations,
}

impl Transfers<'_> {
    /// Resolve only dereferences of known addresses. Keep an unresolved
    /// projection as it is, e.g. the field of a reference parameter.
    fn address(&self,h:&History,place:Slot)->PlaceId {
        self.follow(h,place,|_|{})
    }

    fn follow(&self,h:&History,place:Slot,mut pointer:impl FnMut(&PlaceId))->PlaceId {
        let var = &self.vars[place];
        let mut path = PlaceId::root(var.key.local);
        for part in &var.key.projection {
            if *part == Part::Deref {
                pointer(&path);
                if let Some(s) = h.target(&path) {
                    path = self.vars[s].key.clone();
                    continue;
                }
            }
            path.projection.push(part.clone());
        }
        path
    }

    /// A reborrow through **p reads both p and the pointer behind
    /// it. A field such as x.r may be a pointer in its own right.
    fn supplies(&self,h:&History,input:&Use,s:Slot,id:usize)->bool {
        let mut from_pointer=false;
        let end=self.follow(h,input.slot,|p| {
            if input.op==Operation::Borrow {from_pointer |= h.carries(p,s,id);}
        });
        from_pointer || h.carries(&end,s,id)
    }

    fn lender(&self,id:usize)->&PlaceId {
        &self.vars[self.loans[id].place].key
    }

    fn named(&self,h:&History,id:usize)->bool {
        let key=self.lender(id);
        !key.projection.contains(&Part::Deref) ||
            h.through.get(key.local).is_some_and(|ids|ids.contains(&id))
    }

    /// Assigning the pointer changes what *p denotes. Writing to
    /// *p itself does not. A new issue of the same borrow on a later
    /// pass must not revive the name on an older stored reference.
    fn replace(&self,h:&mut Rc<History>,base:&PlaceId) {
        // StorageDead of a compiler pointer to a static ends the
        // pointer slot. The static named by the program stays put.
        if self.vars[base.local.index()].storage==Storage::Static {return}
        let through=|key:&PlaceId|base.contains(key) &&
            key.projection[base.projection.len()..].contains(&Part::Deref);
        let retired=|id:&usize|through(self.lender(*id));
        if h.through.get(base.local).is_some_and(|ids|ids.iter().any(retired)) {
            Rc::make_mut(h).through.remove(base.local,retired);
            if let Some(set)=&mut Rc::make_mut(h).origins {
                Rc::make_mut(set).retain(|(_,s),_|!through(&self.vars[*s].key));
            }
            History::change(h,|r|r.current && retired(&r.loan),|r| {
                r.current=false;
                if r.points_to.is_some_and(|p|through(&self.vars[p].key)) {r.points_to=None;}
            });
        }
    }

    /// The inputs are read before any of them is moved or overwritten.
    fn received(&self, h: &History, n: Point, dst: &PlaceId) -> (Vec<Stored>,Origins) {
        let mut origins=Origins::new();
        let step = &self.steps[n];
        let mut result = Vec::new();
        if let Some(id) = step.loan.or(step.constant) {
            let l = &self.loans[id];
            if l.how.is_some() {
                if let Some(s)=l.origin(self.vars) {
                    require(&mut origins,dst.clone(),s,Presence::Whole);
                }
                let points_to = (l.source == Source::Reference)
                    .then(|| self.slots.get(&self.address(h, l.place)).copied()).flatten();
                result.push(Stored { in_place: dst.clone(), loan: id, call:None, definition:true, points_to, invalidated: None, detached: false, current:true });
            }
        } else if matches!(step.form, Form::Assign | Form::Aggregate) {
            for (i, u) in step.inputs().enumerate() {
                let src = self.address(h, u.slot);
                let mut field=dst.clone();
                if let Some(parts)=step.components.get(i) {field.projection.extend_from_slice(parts);}
                for held in h.contents(&src) {
                    let mut path=field.clone();
                    path.projection.extend_from_slice(&held.in_place.projection[src.projection.len()..]);
                    // Only this input initializes this field. A sibling
                    // holding the same loan can have different certainty.
                    if let Some(s)=self.loans[held.loan].origin(self.vars) {
                        if held.current && held.invalidated.is_none() {
                            let old=&held.in_place;
                            let proof=h.origins.as_ref().and_then(|m|m.get(&(old.clone(),s)))
                                .cloned().unwrap_or_else(||Presence::Input(n,old.clone()));
                            if proof.known() {require(&mut origins,path.clone(),s,proof);}
                            else {
                                origins.entry((path.clone(),s)).or_insert(proof);
                                // The field containing it can vary even
                                // when the whole input always carries it.
                                if h.required(&src,s) {require(&mut origins,field.clone(),s,Presence::Part);}
                            }
                        }
                    }
                    result.push(Stored { in_place: path, ..held.clone() });
                }
            }
        }
        if step.call.is_some() || step.loan.is_some() || result.is_empty() {
            for &id in &self.rel.assigned[n] {
                if !result.iter().any(|s| s.loan == id) {
                    let current=self.named(h,id);
                    if let Some(s)=self.loans[id].origin(self.vars) {
                        if current && (self.rel.coupled.contains(&(n,id)) ||
                            step.inputs().any(|u|self.supplies(h,u,s,id))) {
                            require(&mut origins,dst.clone(),s,Presence::Whole);
                        }
                    }
                    result.push(Stored { in_place: dst.clone(), loan: id, call:step.call.as_ref().map(|_|n), definition:step.loan.is_none(), points_to: None,
                        invalidated: None, detached: false, current });
                }
            }
        }
        (result,origins)
    }

    fn apply(&self, n: Point, h: &mut Rc<History>) {
        let a = &self.steps[n];
        let killed = &self.rel.kills[n];
        let ids = &self.rel.invalidates[n];
        // A loan already live in rustc at Start(n) bridges into any
        // local whose type region it outlives.
        for force in &self.flow.borrows[n] {
            if ids.contains(&force.id) { continue; }
            for &local in &self.rel.loan_holders[force.id] {
                if !h.reaching.get(local).is_some_and(|ls| ls.contains(&force.id)) {
                    Rc::make_mut(h).reaching.write(local).insert(force.id);
                }
            }
        }
        if a.uses.is_empty() && ids.is_empty() && killed.is_empty() { return; }
        let dst = a.dest().map(|s| self.address(h,s));
        let writes = dst.as_ref().map(|d| self.received(h, n, d));
        let through: BTreeSet<_> = a.inputs().filter(|u| a.call.is_some() &&
                self.vars[u.slot].ty.reference == Some(How::Mutable))
            .filter_map(|u| h.target(&self.vars[u.slot].key)).collect();
        if !through.is_empty() {
            // A call can tie an input to a lifetime inside another
            // argument, e.g. keep(&mut v, &s). Require an actual
            // reaching input, the target address, and rustc's link
            // from the loan to an origin of the target.
            let mut carried=Origins::new();
            for k in &self.rel.kept[n] {
                let Some(s)=self.loans[k.loan].origin(self.vars) else {continue};
                if !a.inputs().any(|u|self.vars[u.slot].root()==k.by &&
                    h.required(&self.vars[u.slot].key,s)) {continue;}
                for &p in &through {
                    let key=&self.vars[p].key;
                    if self.vars[s].key.local!=key.local &&
                        self.rel.loan_holders[k.loan].binary_search(&key.local).is_ok() {
                        require(&mut carried,key.clone(),s,Presence::Whole);
                    }
                }
            }
            if !carried.is_empty() {Rc::make_mut(h).add_origins(carried);}
            // A call can replace its &mut argument's contents. A lifetime
            // tie survives the call, an exact pointer need not.
            History::change(h,|r| r.points_to.is_some() &&
                through.iter().any(|&p| self.vars[p].key.contains(&r.in_place)), |r| r.points_to = None);
        }
        if !ids.is_empty() {
            History::change(h,|r| !r.detached && r.invalidated.is_none() && ids.contains(&r.loan),|r| r.invalidated=Some(n));
            for &loan in ids {
                for &local in &self.rel.loan_holders[loan] {
                    if h.reaching.get(local).is_some_and(|ls| ls.contains(&loan)) {
                        Rc::make_mut(h).region_blocked.write(local).insert((loan, n));
                    }
                }
            }
        }
        let mut redefined = BTreeSet::new();
        for u in &a.uses {
            if matches!(u.op, Operation::Begin | Operation::Close | Operation::Move) {
                let key = &self.vars[u.slot].key;
                if key.projection.is_empty() { redefined.insert(key.local); }
                let h = Rc::make_mut(h);
                h.clear(key);
            }
        }
        if let Some(s) = a.dest() {
            let key = &self.vars[s].key;
            if key.projection.is_empty() { redefined.insert(key.local); }
        }
        if !redefined.is_empty() {
            let mut still_live = BTreeSet::new();
            still_live.extend(self.rel.assigned[n].iter().copied());
            for &e in &self.graph.nodes[n].after {
                still_live.extend(self.flow.along[e].iter().map(|b| b.id));
            }
            for local in redefined {
                if h.reaching.get(local).is_some() {
                    Rc::make_mut(h).reaching.remove(local, |_| true);
                }
                if h.region_blocked.get(local).is_some() {
                    Rc::make_mut(h).region_blocked.remove(local, |_| true);
                }
                for &loan in &still_live {
                    if self.rel.loan_holders[loan].binary_search(&local).is_ok() {
                        Rc::make_mut(h).reaching.write(local).insert(loan);
                    }
                }
            }
        }
        if let (Some(dst), Some((writes,origins))) = (dst, writes) {
            let h = Rc::make_mut(h);
            h.clear(&dst);
            h.add_origins(origins);
            if !writes.is_empty() { h.references.write(dst.local).extend(writes); }
        }
        if let Some(id)=a.loan {
            let key=self.lender(id);
            if key.projection.contains(&Part::Deref) {
                Rc::make_mut(h).through.write(key.local).insert(id);
            }
            for &local in &self.rel.loan_holders[id] {
                if !h.reaching.get(local).is_some_and(|ls| ls.contains(&id)) {
                    Rc::make_mut(h).reaching.write(local).insert(id);
                }
            }
        }
        for u in &a.uses {
            if matches!(u.op,Operation::Move|Operation::Begin|Operation::Close|Operation::Store) {
                self.replace(h,&self.vars[u.slot].key);
            }
        }
        // Conflicts are at Start, kills at Mid. The latter also apply
        // to a reborrow stored in the same instruction. Preserve the
        // resolved address only if it doesn't depend on the old slot.
        if !killed.is_empty() {
            History::change(h,|r| !r.detached && killed.contains(&r.loan),|r| {
                r.detached = true;
                if r.points_to == Some(self.loans[r.loan].place) { r.points_to = None; }
            });
            for &loan in killed {
                for &local in &self.rel.loan_holders[loan] {
                    if h.reaching.get(local).is_some_and(|ls| ls.contains(&loan)) {
                        Rc::make_mut(h).reaching.remove(local, |&l| l == loan);
                    }
                }
            }
        }
    }
}

pub(super) fn analyze(g: &Graph, vars: &[Variable], steps: &[Step], loans: &[Borrow], flow: &Flow, rel: &Relations, ops:&Operations) -> Reaching {
    let tr = Transfers { graph: g, vars, steps, loans, flow, rel, slots: vars.iter().enumerate().map(|(s, v)| (&v.key,s)).collect() };
    let mut entered = vec![Rc::new(History::default()); g.nodes.len()];
    let mut start = History { origins:Some(Rc::default()), ..Default::default() };
    for l in loans.iter().filter(|l| l.source == Source::Parameter) {
        start.references.write(vars[l.into].key.local).insert(Stored {
            in_place: vars[l.into].key.clone(), loan: l.id, call:None, definition:true, points_to: None, invalidated: None, detached: false, current:true,
        });
    }
    let left = g.solve(Direction::Forward, start, History::join, |n, state| {
        crate::checker::budget::Work::Values.charge(state.references.0.len());
        entered[n] = state.clone();
        tr.apply(n, state);
    });
    let joined=ops.joins(g).map(|(id,n,cut)| {
        let mut h=History::default();
        for &w in &g.nodes[n].before {
            if cut.ways.contains(&w) {h.join(&left[g.edges[w].from]);}
        }
        (id,h)
    }).collect();
    Reaching { entered, left, joined }
}
