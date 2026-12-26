//! Endpoints of MIR operands. A route retains each input, including a
//! Move of scratch storage after a Copy or a Ref. The operation at the
//! original source belongs to the arrow, even over several assignments.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Sink {
    Place(Slot),
    /// An existing unnamed destination (e.g. `v[0] = a`) with no column of its own.
    Target(Slot),
    Value(Slot),
    Caller,
    Call(Point),
    /// A field or element of a value being constructed.
    Component { at: Point, of: Slot },
    /// An operator, test, or other use with no such destination.
    Read,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Route {
    /// Operands in execution order. The last consumes the last temporary.
    pub via: Vec<Input>,
    pub to: Sink,
}

#[derive(Default, Debug, Serialize)]
pub(crate) struct Uses {
    pub stores: Vec<Point>,
    pub inputs: Vec<Input>,
    pub drops: Vec<Point>,
    pub closes: Vec<Point>,
    /// Single-use fields of one aggregate. The whole does not have
    /// another reader, nor does any component have two readers.
    split: bool,
}

impl Uses {
    pub fn single(&self) -> bool { self.split || self.inputs.len()+self.drops.len() <= 1 }
}

/// The operation supplying one whole place or a named part. Distinct
/// ways can write the same scratch variable before a single aggregate
/// construction. The last instruction in MIR order has no special role.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Supplier {
    Call(Point),
    Reference(Input),
    Literal(Point),
    Operand(Input),
    Reborrow(Input,usize),
    InPlace,
}

#[derive(Clone,Copy,Debug,Serialize)]
pub(super) struct ThroughReference {
    pub loan:usize,
    pub depth:usize,
}

#[derive(Debug, Serialize)]
pub(crate) struct Routes {
    pub uses: Vec<Uses>,
    /// For a named base, the stars that select a non-Copy target through
    /// the hidden result of Deref or DerefMut.
    pub borrowed_derefs:BTreeMap<Slot,BTreeSet<usize>>,
    pub indexed:BTreeSet<Slot>,
    pub paths: BTreeMap<Input,Vec<Route>>,
    /// This operand leaves its place before a replacement that is
    /// committed or already installed by the time of delivery.
    pub previous:BTreeSet<Input>,
    /// A direct copy of the reference back to its own unchanged
    /// place. Its store accounts for the input as well.
    pub retained:BTreeSet<Input>,
    /// A pending operand can survive a nested block in a later
    /// argument. Each resumption identifies its store and its gap.
    pub pending:BTreeMap<Point,Vec<Way>>,
    /// Where a freshly written value goes, including call results.
    pub result: Vec<Option<Sink>>,
    pub destination: Vec<Option<Point>>,
    /// Stores of the return place reached by an existing named value or
    /// a call result. Other stores construct a result at the expression.
    pub forwarded: BTreeSet<Point>,
    /// A scratch borrow can hold the address of a reference variable.
    /// Which loan of its referent reaches the actual recipient?
    pub(super) reborrowed:BTreeMap<usize,ThroughReference>,
    /// Taking a shared reference through an unnamed mutable one
    /// preserves the first restriction but changes the permission
    /// at the destination. Keep both loan identities.
    pub shared_again:BTreeMap<usize,usize>,
    /// Named descendants initialized by writing this entire place.
    fields:BTreeMap<Slot,Vec<Slot>>,
    supplied:BTreeMap<(Point,Slot),Vec<Supplier>>,
}

impl Table {
    /// A common store can be certain without its particular input
    /// being certain. Other arms can fill an intermediate place with
    /// a literal or a whole aggregate even for a named field transfer.
    pub fn input_choice(&self,i:Input,s:Slot,write:Point)->Vec<(Point,rustviz_words::Fork)> {
        let Some([r])=self.routes.paths.get(&i).map(Vec::as_slice) else {return vec![]};
        let other=r.via.iter().skip(1).flat_map(|&j|{
            &self.routes.uses[self.vars[self.operand(j).slot].root()].stores
        }).copied().filter(|&n|n!=i.at).collect::<BTreeSet<_>>();
        if other.is_empty() {return vec![]}
        let mut origins=vec![i.at];
        for &supply in self.routes.suppliers(write,s) {
            if let Supplier::Operand(j)=supply {
                if self.operand(j).slot==self.operand(i).slot && i!=j {origins.push(j.at);}
            }
        }
        self.alternatives(&origins,other.into_iter().map(|n|(n,write)))
    }

    /// Two inputs are alternatives only if they cannot occur on
    /// the same pass, in either order. Retain the written decision
    /// behind the split, even when the write is after the join.
    pub fn alternatives(&self,origins:&[Point],others:impl Iterator<Item=(Point,Point)>)
        -> Vec<(Point,rustviz_words::Fork)> {
        let mut connected=BTreeSet::new();
        for direction in [Direction::Forward,Direction::Backward] {
            self.graph.visit(origins.iter().copied(),direction,false,|p| {
                connected.insert(p);
                true
            });
        }
        let block=|n|self.graph.at(n).block.index();
        let mut ways=BTreeMap::new();
        for (other,write) in others {
            if connected.contains(&other) || ways.contains_key(&write) {continue;}
            if let Some(split)=self.source.forks.normal(&self.graph,&[block(origins[0])],&[block(other)]) {
                ways.insert(write,split);
            }
        }
        ways.into_iter().collect()
    }
}

impl Routes {
    pub fn suppliers(&self,at:Point,slot:Slot)->&[Supplier] {
        self.supplied.get(&(at,slot)).map_or(&[Supplier::InPlace],Vec::as_slice)
    }
    pub fn fields(&self,slot:Slot)->&[Slot] {
        self.fields.get(&slot).map_or(&[],Vec::as_slice)
    }
}
impl Table {
    pub fn operand(&self, input: Input) -> Use { self.steps[input.at].uses[input.index] }
    pub fn single(&self, s: Slot) -> bool {
        let v = &self.vars[s];
        v.temporary() && self.routes.uses[v.root()].single()
    }
}

struct Index<'a> {
    graph: &'a Graph,
    vars: &'a [Variable],
    steps: &'a [Step],
    temporaries: &'a Temporaries,
    write_targets: &'a BTreeMap<Slot, Name>,
    uses: Vec<Uses>,
    /// Candidate uses of this store, including resumed operands and
    /// stopping at destruction or reassignment. One slot may have several
    /// definitions on different ways through the same operation.
    readers:Vec<Vec<Input>>,
    fields:BTreeMap<PlaceId,Slot>,
}

/// Follow the definition, including projected stores into hidden temporaries
/// and subplaces split out of aggregates. This is the same frontier for an
/// operand, a loan and a call receipt.
fn readers(g:&Graph,ops:&Operations,flow:&Flow,vars:&[Variable],steps:&[Step],temps:&Temporaries,uses:&[Uses])
    -> (Vec<Vec<Input>>,BTreeMap<Point,Vec<Way>>) {
    let mut readers=vec![vec![];steps.len()];
    let mut pending=BTreeMap::<Point,Vec<Way>>::new();
    for (s,access) in uses.iter().enumerate() {
        if !temps.hidden(&vars[s]) || vars[s].guard_of.is_some() || access.inputs.is_empty() {continue}
        for &n in &access.stores {
            let Some(dst)=steps[n].dest() else {continue};
            if vars[dst].root()!=s || !temps.hidden(&vars[dst]) {continue}
            let written=&vars[dst].key.projection;
            // Reaching a gap ends a leg. The two kinds of independent
            // temporary (drop or sole holder) have already stopped the
            // route at the store. A pending operand with no column of
            // its own resumes only if it is still present and live.
            g.through([n],Direction::Forward,|e| {
                if !ops.separates(e) {return true;}
                let value=flow.certainty(g,s,At::Along(e));
                if !value.stored || !value.whole() || !flow.local_live(s,g.edges[e].to) {return false;}
                pending.entry(n).or_default().push(e);
                true
            },|q| {
                if q==n || steps[q].check() {return true;}
                let mut stop=false;
                for (index,u) in steps[q].uses.iter().enumerate() {
                    if vars[u.slot].root()!=s {continue}
                    let proj=&vars[u.slot].key.projection;
                    let covers=written.starts_with(proj);
                    match u.op {
                        Operation::Begin|Operation::Close if u.slot==s => stop=true,
                        Operation::Store if covers => stop=true,
                        Operation::Drop if access.drops.contains(&q) => stop=true,
                        Operation::Copy|Operation::Move|Operation::Borrow => {
                            readers[n].push(Input {at:q,index});
                            stop|=u.op==Operation::Move && covers;
                        }
                        _=>{}
                    }
                }
                !stop
            });
        }
    }
    (readers,pending)
}

/// Where a tracked operand currently sits inside a scratch value.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Track {
    /// The whole value itself.
    Whole,
    /// A specific non-empty component projection.
    At(Vec<Part>),
    /// An unspecified element inside `prefix` (e.g. from `Rvalue::Repeat`).
    Inside(Vec<Part>),
}

impl Track {
    fn parts(&self) -> &[Part] {
        match self {
            Self::Whole => &[],
            Self::At(p) | Self::Inside(p) => p,
        }
    }
    fn exact(&self) -> Option<&[Part]> {
        match self {
            Self::At(p) => Some(p),
            Self::Whole | Self::Inside(_) => None,
        }
    }
    fn inside(&self) -> bool {
        match self {
            Self::Whole => false,
            Self::Inside(_) => true,
            Self::At(p) => p.iter().any(|q| !matches!(q, Part::Deref)),
        }
    }
    fn prepend(&mut self, prefix: &[Part]) {
        if prefix.is_empty() { return; }
        match self {
            Self::Whole => *self = Self::At(prefix.to_vec()),
            Self::At(p) | Self::Inside(p) => { p.splice(0..0, prefix.iter().cloned()); }
        }
    }
    fn mark_inside(&mut self) { *self = Self::Inside(vec![]); }
    fn advance(&mut self, consumed: usize, wrapped: bool) {
        match self {
            Self::Whole => {
                debug_assert_eq!(consumed, 0);
                if wrapped { *self = Self::At(vec![Part::Deref]); }
            }
            Self::At(p) => {
                p.drain(..consumed);
                if wrapped { p.insert(0, Part::Deref); }
                if p.is_empty() { *self = Self::Whole; }
            }
            Self::Inside(p) => {
                p.drain(..consumed);
                if wrapped { p.insert(0, Part::Deref); }
            }
        }
    }
}

impl Index<'_> {
    /// Read each compiler-generated address from its unique store. Stop
    /// at a written receiver, even if it is itself a reference. In a
    /// chain, only cross another anonymous operator result.
    fn projection_base(&self,mut n:Point)->Option<(Slot,usize)> {
        let mut depth=1;
        let mut visited=BTreeSet::new();
        while visited.insert(n) {
            let arg=self.steps[n].inputs().next()?.slot;
            let [issued]=self.uses[arg].stores[..] else {return None};
            let place=self.steps[issued].uses.iter().find(|u|u.op==Operation::Borrow)?.slot;
            // RefForGuard inserts a star before the source binding.
            let mut base=self.vars[place].written.unwrap_or(place);
            while self.vars[base].captured!=Some(base) && !self.vars[base].static_item() &&
                self.vars[base].key.projection.last()==Some(&Part::Deref) {
                base=self.vars[base].parent?;
                depth+=1;
            }
            let v=&self.vars[base];
            if let [prior]=self.uses[base].stores[..] {
                if v.temporary() && self.steps[prior].call.as_ref().is_some_and(|call|call.projection==Some(ProjectionOp::Deref)) {
                    n=prior;
                    continue;
                }
            }
            return Some((v.written.unwrap_or(base),depth))
        }
        None
    }

    /// A value routed into a struct can still have a terminal
    /// place of its own. The MIR component indexes survive nested
    /// aggregates and forwarding through a temporary.
    fn component(&self,dst:Slot,path:&[Part])->Option<Sink> {
        if path.is_empty() {return None;}
        let mut key=self.vars[dst].key.clone();
        key.projection.extend_from_slice(path);
        self.fields.get(&key).copied().map(Sink::Place)
    }

    fn visible_sink(&self, to: Sink) -> bool {
        match to {
            Sink::Caller | Sink::Call(_) => true,
            Sink::Place(s) => !self.temporaries.hidden(&self.vars[s]),
            Sink::Component { of, .. } => of == 0 || !self.temporaries.hidden(&self.vars[of]),
            Sink::Target(_) | Sink::Value(_) | Sink::Read => false,
        }
    }

    /// True when every pair of readers must execute together on any normal
    /// path through them (one post-dominates the other before `store` repeats
    /// or `root` ends). Disjoint match arms and guarded fallthrough arms fail
    /// this check so a borrow at a match head never claims competing arms'
    /// bindings unconditionally.
    fn co_occurring(&self, store: Point, root: Slot, nexts: &[(Input, Track)]) -> bool {
        if nexts.len() <= 1 { return true; }
        let points: Vec<Point> = nexts.iter().map(|(i, _)| i.at).collect();
        let must_reach = |from: Point, target: Point| -> bool {
            if from == target { return true; }
            let mut hit_target = false;
            let mut escaped = false;
            self.graph.visit([from], Direction::Forward, true, |q| {
                if q == target { hit_target = true; return false; }
                if q == from { return true; }
                if q == store || self.graph.nodes[q].after.is_empty() {
                    escaped = true;
                    return false;
                }
                let step = &self.steps[q];
                if step.check() { return true; }
                for u in &step.uses {
                    if self.vars[u.slot].root() != root { continue; }
                    if matches!(u.op, Operation::Begin | Operation::Close | Operation::Store)
                        && u.slot == root
                    {
                        escaped = true;
                        return false;
                    }
                    if u.op == Operation::Drop && self.uses[root].drops.contains(&q) {
                        escaped = true;
                        return false;
                    }
                }
                !escaped
            });
            hit_target && !escaped
        };
        for i in 0..points.len() {
            for j in (i + 1)..points.len() {
                if !must_reach(points[i], points[j]) && !must_reach(points[j], points[i]) {
                    return false;
                }
            }
        }
        true
    }

    fn walk(
        &self,
        start: Input,
        input: Input,
        mut track: Track,
        mut via: Vec<Input>,
        state: &mut (bool, BTreeSet<(Input, Track)>, Vec<Route>),
    ) {
        if !state.1.insert((input, track.clone())) { return; }
        let fan_out = state.0;
        let n = input.at;
        let step = &self.steps[n];
        via.push(input);
        if step.invocation().is_some() { state.2.push(Route { via, to: Sink::Call(n) }); return; }
        if step.form == Form::Return { state.2.push(Route { via, to: self.stored(0) }); return; }
        let Some(dst) = step.dest() else { state.2.push(Route { via, to: Sink::Read }); return; };
        let root = self.vars[dst].root();
        if step.form == Form::Aggregate {
            let ordinal = step.uses[..input.index].iter()
                .filter(|u| matches!(u.op, Operation::Move | Operation::Copy)).count();
            if let Some(part) = step.components.get(ordinal) {
                track.prepend(part);
            } else {
                track.mark_inside();
            }
            let raw_nexts = self.step_readers(n, dst, &track);
            let allowed = raw_nexts.len() <= 1 || (fan_out && self.co_occurring(n, root, &raw_nexts));
            let nexts: Vec<_> = if allowed {
                raw_nexts.into_iter().filter(|(next, _)| !via.contains(next)).collect()
            } else { vec![] };
            if nexts.is_empty() {
                let to = track.exact().and_then(|p| self.component(dst, p))
                    .unwrap_or(Sink::Component { at: n, of: dst });
                state.2.push(Route { via, to });
            } else {
                for (next, next_track) in nexts {
                    self.walk(start, next, next_track, via.clone(), state);
                }
            }
            return;
        }
        if !step.adjustment() && !matches!(step.form, Form::Assign | Form::Raw) {
            state.2.push(Route { via, to: Sink::Read });
            return;
        }
        let inside = track.inside();
        if dst == 0 {
            state.2.push(Route { via, to: if inside { Sink::Component { at: n, of: 0 } } else { self.stored(dst) } });
            return;
        }
        let raw_nexts = self.step_readers(n, dst, &track);
        let allowed = raw_nexts.len() <= 1 || (fan_out && self.co_occurring(n, root, &raw_nexts));
        if raw_nexts.is_empty() || !allowed {
            let to = if let Some(field) = track.exact().and_then(|p| self.component(dst, p)) {
                field
            } else if inside {
                Sink::Component { at: n, of: dst }
            } else if self.steps[start.at].uses[start.index].op == Operation::Copy
                && self.only_read(n, dst, &mut BTreeSet::new())
            {
                Sink::Read
            } else {
                self.stored(dst)
            };
            state.2.push(Route { via, to });
            return;
        }
        for (next, next_track) in raw_nexts {
            if via.contains(&next) {
                state.2.push(Route { via: via.clone(), to: Sink::Place(dst) });
            } else {
                self.walk(start, next, next_track, via.clone(), state);
            }
        }
    }

    fn consume_all(&self, start: Input) -> Vec<Route> {
        // Only a borrow can genuinely be held by several destinations at once;
        // a single move or copy never fans out to multiple destinations.
        let fan_out = self.steps[start.at].uses[start.index].op == Operation::Borrow;
        let mut state = (fan_out, BTreeSet::new(), Vec::new());
        self.walk(start, start, Track::Whole, Vec::new(), &mut state);
        let mut routes = Vec::new();
        for r in state.2 {
            let end = r.via.last().unwrap().at;
            if !routes.iter().any(|old: &Route| old.to == r.to && old.via.last().unwrap().at == end) {
                routes.push(r);
            }
        }
        if routes.len() > 1 {
            if routes.iter().any(|r| self.visible_sink(r.to)) {
                routes.retain(|r| self.visible_sink(r.to));
            } else {
                routes.truncate(1);
            }
        }
        debug_assert!(routes.len() <= 1 || fan_out);
        routes
    }

    /// The last reference made through a scratch reference on
    /// this route. Borrowing the scratch place itself would make
    /// a reference to the reference, a different operation.
    fn reloan(&self,r:&Route)->Option<usize> {
        let mut result=None;
        for i in r.via.iter().skip(1) {
            let step=&self.steps[i.at];
            let u=step.uses[i.index];
            match u.op {
                Operation::Copy|Operation::Move=>(),
                Operation::Borrow=>{
                    let v=&self.vars[u.slot];
                    if !v.temporary() || v.key.projection!=[Part::Deref] ||
                        self.vars[v.root()].ty.reference.is_none() {return None}
                    result=Some(step.loan?);
                }
                _=>return None,
            }
        }
        result
    }

    fn received(&self,via:&[Input])->Option<(usize,ThroughReference)> {
        let (&first,rest)=via.split_first()?;
        let issue=&self.steps[first.at];
        let source=issue.uses[first.index];
        let v=&self.vars[source.slot];
        if source.op!=Operation::Borrow || v.ty.reference.is_none() || v.temporary() {return None}
        // Borrowing a scratch reference adds a layer. Each dereference
        // cancels one layer before it can reach through the named source.
        let mut layers=1;
        for leg in rest {
            let step=&self.steps[leg.at];
            let u=step.uses[leg.index];
            let place=&self.vars[u.slot];
            match (u.op,place.key.projection.as_slice()) {
                // An unprojected copy/move simply forwards this address.
                (Operation::Move|Operation::Copy,[]) if step.form==Form::Assign=>continue,
                (Operation::Borrow,path) if place.temporary() && path.iter().all(|p|*p==Part::Deref)=>{
                    if path.len()>layers {
                        let through=ThroughReference {loan:step.loan?,depth:path.len()-layers};
                        return Some((issue.loan?,through));
                    }
                    layers=layers-path.len()+1;
                }
                _=>return None,
            }
        }
        None
    }

    fn only_read(&self,store:Point,slot:Slot,seen:&mut BTreeSet<Point>) -> bool {
        if !self.temporaries.hidden(&self.vars[slot]) || !seen.insert(store) {return false;}
        let readers=&self.readers[store];
        !readers.is_empty() && readers.iter().all(|r| {
            let step=&self.steps[r.at];
            if step.invocation().is_some() || matches!(step.form,Form::Aggregate|Form::Return|Form::Raw) {
                return false;
            }
            if step.adjustment() || step.form==Form::Assign {
                step.dest().is_some_and(|d| self.only_read(r.at,d,seen))
            } else { true }
        })
    }

    fn stored(&self,slot:Slot) -> Sink {
        let v=&self.vars[slot];
        if v.returns_to_caller() {return Sink::Caller;}
        if self.temporaries.hidden(v) {
            if self.write_targets.contains_key(&slot) {
                return Sink::Target(slot);
            }
            // A discarded value, or a value consumed by an operation
            // with no addressable destination. It has no second column.
            Sink::Value(slot)
        } else { Sink::Place(slot) }
    }
    fn through(&self,n:Point,slot:Slot) -> Option<Input> {
        let mut nexts = self.step_readers(n, slot, &Track::Whole);
        (nexts.len() == 1).then(|| nexts.pop().unwrap().0)
    }

    fn step_readers(&self,store:Point,slot:Slot,track:&Track) -> Vec<(Input,Track)> {
        let v=&self.vars[slot];
        if !self.temporaries.hidden(v) || self.vars[v.root()].guard_of.is_some() {return vec![];}
        // Combine the store's own projection inside `root` with `track`
        // so stores into a projected hidden place (e.g. `(*_box).1.0.0`)
        // match subsequent reads of the enclosing hidden place.
        let mut combined=track.clone();
        combined.prepend(&self.vars[slot].key.projection);
        // Looking at a discriminant or a length does not consume a
        // component. Follow each matching transfer, including reborrows
        // of projections through an intermediate reference.
        let path=combined.parts();
        let mut out=vec![];
        for &input in &self.readers[store] {
            let op=self.steps[input.at].uses[input.index];
            let read=&self.vars[op.slot].key.projection;
            let (consumed,wrapped)=match op.op {
                Operation::Copy|Operation::Move if path.starts_with(read)=>(read.len(),false),
                Operation::Borrow if read.strip_prefix(path).is_some_and(|p|p.first()==Some(&Part::Deref))=>(path.len(),false),
                // &r keeps a reference to the whole scratch value.
                // Carry its component one dereference deeper. This is
                // different from reborrowing the referent with &*r.
                Operation::Borrow if path.starts_with(read) && self.vars[op.slot].ty.reference.is_some()=>(read.len(),true),
                _=>continue,
            };
            let mut next=combined.clone();
            next.advance(consumed,wrapped);
            out.push((input,next));
        }
        out
    }
}

/// A displayed transfer can span several MIR stores. Its recipient
/// must still name the value that left at the first input, even if
/// that place is filled from another operand in the meantime.
fn previous_values(g:&Graph,vars:&[Variable],steps:&[Step],paths:&BTreeMap<Input,Vec<Route>>)
    -> BTreeSet<Input> {
    let mut rank=vec![0;steps.len()];
    for (i,&n) in g.order.iter().enumerate() {rank[n]=i;}
    let mut delayed=Vec::new();
    let mut pending=BTreeMap::<Point,Vec<Slot>>::new();
    for (&input,routes) in paths {
        let op=steps[input.at].uses[input.index];
        if vars[op.slot].temporary() || !matches!(op.op,Operation::Copy|Operation::Move) {continue}
        let [r]=routes.as_slice() else {continue};
        let target=match r.to {
            Sink::Place(dst)=>dst,
            Sink::Component {of:dst,..} if dst!=op.slot=>dst,
            _=>continue,
        };
        let (first,last)=(input.at,r.via.last().unwrap().at);
        if rank[first]>=rank[last] {continue}
        delayed.push((input,last,op.slot,target==op.slot));
        if target==op.slot || !matches!(r.to,Sink::Place(_)) || vars[target].temporary() {continue}

        // Where is a replacement on its way? The input must already
        // have occurred, and every continuation must reach the store.
        // The two frontiers exclude a different arm or another pass.
        let mut window=BTreeSet::new();
        g.visit([first],Direction::Forward,false,|n| {
            if rank[n]>rank[last] {return false}
            window.insert(rank[n]);
            n!=last
        });
        let mut finishes=BTreeSet::from([last]);
        for &i in window.iter().rev() {
            let n=g.order[i];
            let next=&g.nodes[n].after;
            if !next.is_empty() && next.iter().all(|&e|finishes.contains(&g.edges[e].to)) {
                finishes.insert(n);
            }
        }
        let mut started=BTreeSet::from([first]);
        for i in window {
            let n=g.order[i];
            if n==first {continue}
            if g.nodes[n].before.iter().all(|&e|started.contains(&g.edges[e].from)) {
                started.insert(n);
                if finishes.contains(&n) {pending.entry(n).or_default().push(target);}
            }
        }
    }

    let mut previous=BTreeSet::new();
    for (input,last,slot,back) in delayed {
        let covers=|dst:Slot|vars[dst].key.contains(&vars[slot].key);
        let mut uncovered=false;
        g.visit([last],Direction::Backward,false,|q| {
            if q==input.at {uncovered=true;return false}
            // The delivery back to the source is not an intervening write.
            !uncovered && rank[q]>rank[input.at] && (back && q==last || !steps[q].dest().is_some_and(covers))
                && !pending.get(&q).is_some_and(|writes|writes.iter().copied().any(covers))
        });
        if !uncovered {previous.insert(input);}
    }
    previous
}

pub(super) fn analyze(g:&Graph,ops:&Operations,flow:&Flow,vars: &[Variable], steps: &[Step], borrows:&[Borrow], drops: &BTreeMap<Point,Destruction>,
                      temporaries:&Temporaries,write_targets:&BTreeMap<Slot,Name>) -> Routes {
    let mut uses: Vec<_> = (0..vars.len()).map(|_| Uses::default()).collect();
    for (n, step) in steps.iter().enumerate() {
        if step.check() { continue; }
        for (index, u) in step.uses.iter().enumerate() {
            let access = &mut uses[vars[u.slot].root()];
            match u.op {
                Operation::Store => access.stores.push(n),
                Operation::Close => access.closes.push(n),
                Operation::Drop => {
                    if drops.get(&n).is_some_and(|d| d.frequency != Frequency::Never) {
                        access.drops.push(n);
                    }
                }
                Operation::Move | Operation::Copy | Operation::Read | Operation::Borrow |
                Operation::Address | Operation::Inspect => access.inputs.push(Input { at:n,index }),
                Operation::Begin | Operation::Mention | Operation::Check => {}
            }
        }
    }
    for (s,u) in uses.iter_mut().enumerate() {
        if !vars[s].temporary() || u.inputs.len()<2 || !u.drops.is_empty() {continue;}
        let [store]=u.stores[..] else {continue};
        if steps[store].form!=Form::Aggregate {continue;}
        let mut fields=BTreeSet::new();
        u.split=u.inputs.iter().all(|i| {
            let op=steps[i.at].uses[i.index];
            let q=&vars[op.slot].key.projection;
            match (op.op,&q[..]) {
                (Operation::Move|Operation::Copy,[Part::Field(f)]) |
                (Operation::Borrow,[Part::Field(f),Part::Deref]) => fields.insert(*f),
                _=>false,
            }
        });
    }
    let (readers,pending)=readers(g,ops,flow,vars,steps,temporaries,&uses);
    let mut fields=BTreeMap::new();
    for u in steps.iter().flat_map(|s|&s.uses) {
        if !matches!(u.op,Operation::Store|Operation::Move|Operation::Copy|Operation::Read|Operation::Borrow|Operation::Inspect) {continue}
        let mut field=u.slot;
        while let Some(up)=vars[field].parent {
            let v=&vars[field];
            if v.field && matches!(v.storage,Storage::Binding|Storage::Argument) &&
                v.written.is_none() && v.behind_ref.is_none() {
                fields.insert(v.key.clone(),field);
            }
            field=up;
        }
    }
    let idx = Index { graph: g, vars, steps, uses, temporaries, write_targets, readers, fields };
    let mut paths = BTreeMap::new();
    let mut reborrowed=BTreeMap::new();
    let mut shared_again=BTreeMap::new();
    let mut made_again=BTreeMap::new();
    for u in &idx.uses {
        for &input in &u.inputs {
            let routes = idx.consume_all(input);
            if routes.len() == 1 {
                if let Some((source,received))=idx.received(&routes[0].via) {
                    reborrowed.insert(source,received);
                } else if let Some(last)=idx.reloan(&routes[0]) {
                    let step=&steps[input.at];
                    let u=step.uses[input.index];
                    if u.op==Operation::Borrow {
                        if let Some(first)=step.loan {
                            if borrows[first].how==Some(How::Mutable) && borrows[last].how==Some(How::Shared) {
                                shared_again.insert(first,last);
                            }
                        }
                    } else if matches!(u.op,Operation::Move|Operation::Copy)
                        && !vars[u.slot].temporary() && vars[u.slot].ty.reference.is_some() {
                        made_again.insert(input,last);
                    }
                }
            }
            paths.insert(input,routes);
        }
    }
    let destination: Vec<_>=steps.iter().enumerate().map(|(n,a)| {
        let dst=a.dest()?;
        Some(idx.through(n,dst).and_then(|i| {
            let rs = &paths[&i];
            (rs.len() == 1).then(|| rs[0].via.last().unwrap().at)
        }).unwrap_or(n))
    }).collect();
    let result: Vec<_> = steps.iter().enumerate().map(|(n,a)| {
        let dst = a.dest()?;
        if dst == 0 { return Some(idx.stored(dst)); }
        Some(idx.through(n,dst).and_then(|i| {
            let rs = &paths[&i];
            (rs.len() == 1).then(|| rs[0].to)
        }).unwrap_or_else(||idx.stored(dst)))
    }).collect();
    let mut forwarded = BTreeSet::new();
    let mut supplied=BTreeMap::<(Point,Slot),Vec<Supplier>>::new();
    for (input,routes) in &paths {
        let u = steps[input.at].uses[input.index];
        let v = &vars[u.slot];
        for path in routes {
            if let Sink::Place(s)=path.to {
                // A reborrow creates a new reference. A chain of copies
                // and moves passes on this operand itself.
                if let Some(&id)=made_again.get(input) {
                    let at=path.via.last().unwrap().at;
                    supplied.entry((at,s)).or_default().push(Supplier::Reborrow(*input,id));
                } else if !v.temporary() && path.via.iter().all(|i|
                    matches!(steps[i.at].uses[i.index].op,Operation::Move|Operation::Copy))
                {
                    let at=path.via.last().unwrap().at;
                    supplied.entry((at,s)).or_default().push(Supplier::Operand(*input));
                }
                // A named temporary with a drawn lifetime can be
                // the lender just as a source binding can.
                if u.op==Operation::Borrow && !temporaries.hidden(v) &&
                    steps[input.at].loan.is_some_and(|id|borrows[id].how.is_some()) {
                    let at=path.via.last().unwrap().at;
                    let entry = supplied.entry((at,s)).or_default();
                    if !entry.contains(&Supplier::Reference(*input)) {
                        entry.push(Supplier::Reference(*input));
                    }
                }
            }
            if path.to != Sink::Caller { continue; }
            if !matches!(u.op, Operation::Move | Operation::Copy | Operation::Borrow)
                || u.slot == 0 || temporaries.hidden(v) { continue; }
            forwarded.insert(path.via.last().unwrap().at);
        }
    }
    for (n,step) in steps.iter().enumerate() {
        if step.invocation().is_some() && result[n] == Some(Sink::Caller) {
            forwarded.insert(destination[n].unwrap());
        }
    }
    let mut fields=BTreeMap::<Slot,Vec<Slot>>::new();
    for &part in idx.fields.values() {
        let mut ancestor=vars[part].parent;
        while let Some(s)=ancestor {
            fields.entry(s).or_default().push(part);
            ancestor=vars[s].parent;
        }
    }
    for (n,step) in steps.iter().enumerate() {
        let (Some(at),Some(Sink::Place(s)))=(destination[n],result[n]) else {continue};
        let item=if step.invocation().is_some() {Some(Supplier::Call(n))}
            else if step.literal {Some(Supplier::Literal(n))}
            else {None};
        if let Some(item)=item {supplied.entry((at,s)).or_default().push(item);}
        for path in &step.literals {
            if let Some(Sink::Place(field))=idx.component(s,path) {
                supplied.entry((at,field)).or_default().push(Supplier::Literal(n));
            }
        }
    }
    // Every way into `at` must pass a named supplier; otherwise naming only
    // some ways says too much, and `InPlace` speaks for all of them.
    supplied.retain(|&(at, _), list| {
        let stop: BTreeSet<Point> = list.iter().map(|s| match *s {
            Supplier::Call(n) | Supplier::Literal(n) => n,
            Supplier::Reference(i) | Supplier::Operand(i) | Supplier::Reborrow(i,_) => i.at,
            Supplier::InPlace => at,
        }).collect();
        let mut uncovered = false;
        g.visit([at], Direction::Backward, true, |q| {
            if stop.contains(&q) { return false; }
            if q == 0 { uncovered = true; return false; }
            true
        });
        !uncovered
    });
    let mut borrowed_derefs=BTreeMap::<_,BTreeSet<_>>::new();
    let mut indexed=BTreeSet::new();
    for (n,step) in steps.iter().enumerate() {
        let Some(projection)=step.call.as_ref().and_then(|call|call.projection) else {continue};
        let Some(dst)=step.dest() else {continue};
        let result=&vars[dst].ty;
        if result.pointee_copy {continue}
        let Some((base,depth))=idx.projection_base(n) else {continue};
        match projection {
            ProjectionOp::Deref => {borrowed_derefs.entry(base).or_default().insert(depth);}
            // A slice produced by a range is not an element. In particular,
            // &bytes[a..b] says nothing about Copy of bytes[i].
            ProjectionOp::Index => if result.pointee_sized {indexed.insert(base);}
        }
    }
    let previous=previous_values(g,vars,steps,&paths);
    let mut retained=BTreeSet::new();
    for (&(at,s),sources) in &supplied {
        let place=&vars[s].key;
        if vars[s].ty.reference!=Some(How::Shared) ||
            !place.projection.iter().all(|p|matches!(p,Part::Field(_))) {continue}
        for &source in sources {
            let Supplier::Operand(i)=source else {continue};
            let read=steps[i.at].uses[i.index];
            if read.slot!=s || read.op!=Operation::Copy || paths[&i].len()!=1 {continue}
            // An operand can cross other instructions before its
            // delivery. Even two identical places can then differ.
            let mut same=true;
            let mut delivered=false;
            g.visit([i.at],Direction::Forward,true,|q| {
                if q==at {delivered=true;return false}
                if q!=i.at && steps[q].uses.iter().any(|u|vars[u.slot].key.contains(place)) {same=false;}
                same
            });
            if same && delivered && !previous.contains(&i) {retained.insert(i);}
        }
    }
    Routes { shared_again, retained, previous, borrowed_derefs, indexed, uses:idx.uses, paths, pending, result, destination, forwarded, reborrowed,fields,supplied }
}
