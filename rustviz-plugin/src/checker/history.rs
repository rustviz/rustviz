//! Reaching reasons. Borrowck answers whether a use would conflict or
//! require a moved value. To name the move, or distinguish the two fields
//! with the same lifetime, keep the operands of the stores that reach it.
//! In particular, overwriting a field replaces its reference even if the
//! old lifetime is still needed by the type of the whole struct.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Taken {
    pub place: Slot,
    pub at: Point,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Stored {
    /// An aggregate may have fields the program never projects.
    pub in_place: PlaceId,
    pub loan: usize,
    /// Exact address known from a Ref operand. A constraint tying two
    /// lifetimes, e.g. through a function signature, isn't an address.
    pub points_to: Option<Slot>,
    /// A use here would extend the lifetime past this invalidation.
    pub invalidated: Option<Point>,
}

#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) struct History {
    taken: BTreeSet<Taken>,
    references: BTreeSet<Stored>,
}

impl History {
    fn join(&mut self, other: &Self) {
        self.taken.extend(&other.taken);
        self.references.extend(other.references.iter().cloned());
    }

    pub fn moves<'a>(&'a self, vars: &'a [Variable], key: &'a PlaceId) -> impl Iterator<Item=Taken> + 'a {
        self.taken.iter().copied().filter(|m| {
            let other = &vars[m.place].key;
            key.contains(other) || other.contains(key)
        })
    }

    pub fn contents<'a>(&'a self, key: &'a PlaceId) -> impl Iterator<Item=&'a Stored> {
        self.references.iter().filter(move |s| key.contains(&s.in_place))
    }

    pub fn target(&self, key: &PlaceId) -> Option<Slot> {
        let mut ts = self.contents(key).filter(|s| &s.in_place == key && s.invalidated.is_none())
            .filter_map(|s| s.points_to);
        let first = ts.next()?;
        ts.all(|other| other == first).then_some(first)
    }

    fn clear(&mut self, vars: &[Variable], key: &PlaceId) {
        self.taken.retain(|m| !key.contains(&vars[m.place].key));
        self.references.retain(|r| !key.contains(&r.in_place));
    }

    fn invalidate(&mut self, ids: &[usize], n: Point) {
        if ids.is_empty() || self.references.is_empty() { return; }
        for mut r in std::mem::take(&mut self.references) {
            if r.invalidated.is_none() && ids.contains(&r.loan) { r.invalidated = Some(n); }
            self.references.insert(r);
        }
    }
}

pub(crate) struct Reaching {
    entered: Vec<Rc<History>>,
    left: Vec<Rc<History>>,
}
impl Reaching {
    pub fn get(&self, graph: &Graph, at: At) -> &History {
        match at {
            At::Before(n) => &self.entered[n],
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

    /// The inputs are read before any of them is moved or overwritten.
    fn received(&self, h: &History, n: Point, dst: &PlaceId) -> Vec<Stored> {
        let step = &self.steps[n];
        let mut result = Vec::new();
        if let Some(id) = step.loan.or(step.constant) {
            let l = &self.loans[id];
            if l.how.is_some() {
                let points_to = (l.source == Source::Reference)
                    .then(|| self.slots.get(&self.address(h, l.place)).copied()).flatten();
                result.push(Stored { in_place: dst.clone(), loan: id, points_to, invalidated: None });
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
                    result.push(Stored { in_place: dst.clone(), loan: id, points_to: None, invalidated: None });
                }
            }
        }
        result
    }

    fn apply(&self, n: Point, h: &mut Rc<History>) {
        let a = &self.steps[n];
        if a.uses.is_empty() && self.rel.invalidates[n].is_empty() { return; }
        let dst = a.dest().map(|s| self.address(h,s));
        let writes = dst.as_ref().map(|d| self.received(h, n, d));
        let through: BTreeSet<_> = a.inputs().filter(|u| a.call.is_some() &&
                self.vars[u.slot].ty.reference == Some(How::Mutable))
            .filter_map(|u| h.target(&self.vars[u.slot].key)).collect();
        if !through.is_empty() && h.references.iter().any(|s| s.points_to.is_some() &&
                through.iter().any(|&p| self.vars[p].key.contains(&s.in_place))) {
            // A call can replace its &mut argument's contents. A lifetime
            // tie survives the call, an exact pointer need not.
            let h = Rc::make_mut(h);
            for mut r in std::mem::take(&mut h.references) {
                if through.iter().any(|&p| self.vars[p].key.contains(&r.in_place)) {
                    r.points_to = None;
                }
                h.references.insert(r);
            }
        }
        let ids = &self.rel.invalidates[n];
        if !ids.is_empty() && h.references.iter().any(|r| r.invalidated.is_none() && ids.contains(&r.loan)) {
            Rc::make_mut(h).invalidate(ids,n);
        }
        for u in &a.uses {
            if matches!(u.op, Operation::Begin | Operation::Close | Operation::Move) {
                let h = Rc::make_mut(h);
                h.clear(self.vars, &self.vars[u.slot].key);
                if u.op == Operation::Move { h.taken.insert(Taken { place: u.slot, at: n }); }
            }
        }
        if let (Some(dst), Some(writes)) = (dst, writes) {
            let h = Rc::make_mut(h);
            h.clear(self.vars, &dst);
            h.references.extend(writes);
        }
    }
}

pub(super) fn analyze(g: &Graph, vars: &[Variable], steps: &[Step], loans: &[Borrow], rel: &Relations) -> Reaching {
    let tr = Transfers { vars, steps, loans, rel, slots: vars.iter().enumerate().map(|(s, v)| (&v.key,s)).collect() };
    let mut entered = vec![Rc::new(History::default()); g.nodes.len()];
    let mut start = History::default();
    for l in loans.iter().filter(|l| l.source == Source::Parameter) {
        start.references.insert(Stored {
            in_place: vars[l.into].key.clone(), loan: l.id, points_to: None, invalidated: None,
        });
    }
    let left = g.solve(Direction::Forward, start, History::join, |n, state| {
        crate::work::work(crate::work::Work::Values, state.taken.len() + state.references.len());
        entered[n] = state.clone();
        tr.apply(n, state);
    });
    Reaching { entered, left }
}
