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
    Reference(Point),
    Literal(Point),
    Operand(Input),
    InPlace,
}

#[derive(Debug, Serialize)]
pub(crate) struct Routes {
    pub uses: Vec<Uses>,
    pub paths: BTreeMap<Input,Route>,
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
    pub reborrowed:BTreeMap<usize,usize>,
    /// Named descendants initialized by writing this entire place.
    fields:BTreeMap<Slot,Vec<Slot>>,
    supplied:BTreeMap<(Point,Slot),Vec<Supplier>>,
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// A value routed into a struct can still have a terminal
    /// place of its own. The MIR component indexes survive nested
    /// aggregates and forwarding through a temporary.
    fn component(&self,dst:Slot,path:&[Part])->Option<Sink> {
        if path.is_empty() {return None;}
        let mut key=self.vars[dst].key.clone();
        key.projection.extend_from_slice(path);
        self.fields.get(&key).copied().map(Sink::Place)
    }

    fn consume(&self, via:&mut Vec<Input>,start:Input) -> Sink {
        let mut input=start;
        // The part of the current value that holds the original
        // operand. A whole-value copy carries the same component on.
        let mut track=Track::Whole;
        loop {
            let n=input.at;
            let step=&self.steps[n];
            via.push(input);
            if step.invocation().is_some() {return Sink::Call(n);}
            if step.form==Form::Return {return Sink::Caller;}
            let Some(dst)=step.dest() else {return Sink::Read};
            if step.form==Form::Aggregate {
                let ordinal=step.uses[..input.index].iter()
                    .filter(|u|matches!(u.op,Operation::Move|Operation::Copy)).count();
                if let Some(part)=step.components.get(ordinal) {
                    track.prepend(part);
                } else {
                    track.mark_inside();
                }
                if let Some(next)=self.channel(n,dst,&mut track) {
                    if !via.contains(&next) {input=next;continue;}
                }
                return track.exact().and_then(|p| self.component(dst,p))
                    .unwrap_or(Sink::Component {at:n,of:dst});
            }
            if !step.adjustment() && !matches!(step.form,Form::Assign|Form::Raw) {return Sink::Read;}
            let inside=track.inside();
            if dst==0 {
                return if inside { Sink::Component {at:n,of:0} } else { Sink::Caller };
            }
            let Some(next)=self.channel(n,dst,&mut track) else {
                if let Some(field)=track.exact().and_then(|p| self.component(dst,p)) {return field;}
                // An input still inside a component of a forwarded
                // aggregate did not itself supply the entire destination.
                if inside {
                    return Sink::Component {at:n,of:dst};
                }
                if self.steps[start.at].uses[start.index].op==Operation::Copy
                    && self.only_read(n,dst,&mut BTreeSet::new()) {
                    return Sink::Read;
                }
                return self.stored(dst);
            };
            if via.contains(&next) {return Sink::Place(dst);}
            input=next;
        }
    }

    fn received(&self,via:&[Input])->Option<(usize,usize)> {
        let (&first,rest)=via.split_first()?;
        let issue=&self.steps[first.at];
        let source=issue.uses[first.index];
        let v=&self.vars[source.slot];
        if source.op!=Operation::Borrow || v.ty.reference.is_none() || v.temporary() {return None}
        for leg in rest {
            let step=&self.steps[leg.at];
            let u=step.uses[leg.index];
            let place=&self.vars[u.slot];
            match (u.op,place.key.projection.as_slice()) {
                // An unprojected copy/move simply forwards this address.
                (Operation::Move|Operation::Copy,[]) if step.form==Form::Assign=>continue,
                // The first * cancels &. The other one reads through
                // the reference itself. An ordinary &r lacks this use.
                (Operation::Borrow,[Part::Deref,Part::Deref]) if place.temporary()=>
                    return Some((issue.loan?,step.loan?)),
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
        if self.temporaries.hidden(v) {
            if self.write_targets.contains_key(&slot) {
                return Sink::Target(slot);
            }
            // A discarded value, or a value consumed by an operation
            // with no addressable destination. It has no second column.
            Sink::Value(slot)
        } else { Sink::Place(slot) }
    }
    fn through(&self,n:Point,slot:Slot) -> Option<Input> {self.channel(n,slot,&mut Track::Whole)}

    fn channel(&self,store:Point,slot:Slot,track:&mut Track) -> Option<Input> {
        let v=&self.vars[slot];
        if !self.temporaries.hidden(v) || self.vars[v.root()].guard_of.is_some() {return None;}
        // Combine the store's own projection inside `root` with `track`
        // so stores into a projected hidden place (e.g. `(*_box).1.0.0`)
        // match subsequent reads of the enclosing hidden place.
        let mut combined=track.clone();
        combined.prepend(&self.vars[slot].key.projection);
        // Looking at a discriminant or a length does not consume a
        // component. Follow its unique transfer, including a reborrow
        // of a projection through an intermediate reference.
        let path=combined.parts();
        let mut take=None;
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
            if take.replace((input,consumed,wrapped)).is_some() {return None}
        }
        let (input,consumed,wrapped)=take?;
        combined.advance(consumed,wrapped);
        *track=combined;
        Some(input)
    }
}

pub(super) fn analyze(g:&Graph,ops:&Operations,flow:&Flow,vars: &[Variable], steps: &[Step], drops: &BTreeMap<Point,Destruction>,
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
    let idx = Index { vars, steps, uses, temporaries, write_targets, readers, fields };
    let mut paths = BTreeMap::new();
    let mut reborrowed=BTreeMap::new();
    for u in &idx.uses {
        for &input in &u.inputs {
            let mut via = Vec::new();
            let to = idx.consume(&mut via,input);
            if let Some((source,received))=idx.received(&via) {
                reborrowed.insert(source,received);
            }
            paths.insert(input,Route { via,to });
        }
    }
    let destination: Vec<_>=steps.iter().enumerate().map(|(n,a)| {
        let dst=a.dest()?;
        Some(idx.through(n,dst).map_or(n,|i| paths[&i].via.last().unwrap().at))
    }).collect();
    let result: Vec<_> = steps.iter().enumerate().map(|(n,a)| {
        let dst = a.dest()?;
        if dst == 0 { return Some(Sink::Caller); }
        Some(idx.through(n,dst).map_or_else(||idx.stored(dst),|i| paths[&i].to))
    }).collect();
    let mut forwarded = BTreeSet::new();
    let mut supplied=BTreeMap::<(Point,Slot),Vec<Supplier>>::new();
    for (input,path) in &paths {
        let u = steps[input.at].uses[input.index];
        let v = &vars[u.slot];
        if let Sink::Place(s)=path.to {
            // A reborrow creates a new reference. A chain of copies
            // and moves passes on this operand itself.
            if !v.temporary() && path.via.iter().all(|i|
                matches!(steps[i.at].uses[i.index].op,Operation::Move|Operation::Copy))
            {
                let at=path.via.last().unwrap().at;
                supplied.entry((at,s)).or_default().push(Supplier::Operand(*input));
            }
        }
        if path.to != Sink::Caller { continue; }
        if !matches!(u.op, Operation::Move | Operation::Copy | Operation::Borrow)
            || u.slot == 0 || temporaries.hidden(v) { continue; }
        forwarded.insert(path.via.last().unwrap().at);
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
            else if step.loan.is_some() && step.inputs().any(|u|u.op==Operation::Borrow && !vars[u.slot].temporary()) {
                Some(Supplier::Reference(n))
            } else {None};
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
            Supplier::Call(n) | Supplier::Literal(n) | Supplier::Reference(n) => n,
            Supplier::Operand(i) => i.at,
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
    Routes { uses:idx.uses, paths, pending, result, destination, forwarded, reborrowed,fields,supplied }
}
