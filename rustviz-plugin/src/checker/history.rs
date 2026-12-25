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

#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) struct History {
    references: ByLocal<Stored>,
    /// References issued through the current value of each local.
    /// This also covers loans that rustc tracks only in the type of
    /// an opaque collection or a call result.
    through: ByLocal<usize>,
}

impl History {
    fn join(&mut self, other: &Self) {
        self.references.join(&other.references);
        self.through.join(&other.through);
    }

    pub fn contents<'a>(&'a self, key: &'a PlaceId) -> impl Iterator<Item=&'a Stored> {
        self.references.get(key.local).into_iter().flatten().filter(move |s| key.contains(&s.in_place))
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

    fn clear(&mut self, key: &PlaceId) {
        self.references.remove(key.local, |r| key.contains(&r.in_place));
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
    pub fn get(&self, graph: &Graph, at: At) -> &History {
        match at {
            At::Before(n) => &self.entered[n],
            At::Entering(id,_)=>&self.joined[&id],
            At::Along(e) => &self.left[graph.edges[e].from],
        }
    }
}

struct Transfers<'a> {
    vars: &'a [Variable],
    slots: BTreeMap<&'a PlaceId, Slot>,
    steps: &'a [Step],
    loans: &'a [Borrow],
    rel: &'a Relations,
}

impl Transfers<'_> {
    /// Resolve only dereferences of known addresses. Keep an unresolved
    /// projection as it is, e.g. the field of a reference parameter.
    fn address(&self, h: &History, place: Slot) -> PlaceId {
        let var = &self.vars[place];
        let mut path = PlaceId::root(var.key.local);
        for part in &var.key.projection {
            if *part == Part::Deref {
                if let Some(s) = h.target(&path) {
                    path = self.vars[s].key.clone();
                    continue;
                }
            }
            path.projection.push(part.clone());
        }
        path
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
            History::change(h,|r|r.current && retired(&r.loan),|r| {
                r.current=false;
                if r.points_to.is_some_and(|p|through(&self.vars[p].key)) {r.points_to=None;}
            });
        }
    }

    /// The inputs are read before any of them is moved or overwritten.
    fn received(&self, h: &History, n: Point, dst: &PlaceId) -> Vec<Stored> {
        let step = &self.steps[n];
        let mut result = Vec::new();
        if let Some(id) = step.loan.or(step.constant) {
            let l = &self.loans[id];
            if l.how.is_some() {
                let points_to = (l.source == Source::Reference)
                    .then(|| self.slots.get(&self.address(h, l.place)).copied()).flatten();
                result.push(Stored { in_place: dst.clone(), loan: id, call:None, definition:true, points_to, invalidated: None, detached: false, current:true });
            }
        } else if matches!(step.form, Form::Assign | Form::Aggregate) {
            for (i, u) in step.inputs().enumerate() {
                let src = self.address(h, u.slot);
                for held in h.contents(&src) {
                    let mut path = dst.clone();
                    if let Some(parts) = step.components.get(i) { path.projection.extend_from_slice(parts); }
                    path.projection.extend_from_slice(&held.in_place.projection[src.projection.len()..]);
                    result.push(Stored { in_place: path, ..held.clone() });
                }
            }
        }
        if step.call.is_some() || step.loan.is_some() || result.is_empty() {
            for &id in &self.rel.assigned[n] {
                if !result.iter().any(|s| s.loan == id) {
                    result.push(Stored { in_place: dst.clone(), loan: id, call:step.call.as_ref().map(|_|n), definition:step.loan.is_none(), points_to: None,
                        invalidated: None, detached: false, current:self.named(h,id) });
                }
            }
        }
        result
    }

    fn apply(&self, n: Point, h: &mut Rc<History>) {
        let a = &self.steps[n];
        let killed = &self.rel.kills[n];
        if a.uses.is_empty() && self.rel.invalidates[n].is_empty() && killed.is_empty() { return; }
        let dst = a.dest().map(|s| self.address(h,s));
        let writes = dst.as_ref().map(|d| self.received(h, n, d));
        let through: BTreeSet<_> = a.inputs().filter(|u| a.call.is_some() &&
                self.vars[u.slot].ty.reference == Some(How::Mutable))
            .filter_map(|u| h.target(&self.vars[u.slot].key)).collect();
        if !through.is_empty() {
            // A call can replace its &mut argument's contents. A lifetime
            // tie survives the call, an exact pointer need not.
            History::change(h,|r| r.points_to.is_some() &&
                through.iter().any(|&p| self.vars[p].key.contains(&r.in_place)), |r| r.points_to = None);
        }
        let ids = &self.rel.invalidates[n];
        if !ids.is_empty() {
            History::change(h,|r| !r.detached && r.invalidated.is_none() && ids.contains(&r.loan),|r| r.invalidated=Some(n));
        }
        for u in &a.uses {
            if matches!(u.op, Operation::Begin | Operation::Close | Operation::Move) {
                let h = Rc::make_mut(h);
                h.clear(&self.vars[u.slot].key);
            }
        }
        if let (Some(dst), Some(writes)) = (dst, writes) {
            let h = Rc::make_mut(h);
            h.clear(&dst);
            if !writes.is_empty() { h.references.write(dst.local).extend(writes); }
        }
        if let Some(id)=a.loan {
            let key=self.lender(id);
            if key.projection.contains(&Part::Deref) {
                Rc::make_mut(h).through.write(key.local).insert(id);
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
        }
    }
}

pub(super) fn analyze(g: &Graph, vars: &[Variable], steps: &[Step], loans: &[Borrow], rel: &Relations, ops:&Operations) -> Reaching {
    let tr = Transfers { vars, steps, loans, rel, slots: vars.iter().enumerate().map(|(s, v)| (&v.key,s)).collect() };
    let mut entered = vec![Rc::new(History::default()); g.nodes.len()];
    let mut start = History::default();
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
