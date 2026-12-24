//! Endpoints of MIR operands. A route retains each input, including a
//! Move of scratch storage after a Copy or a Ref. The operation at the
//! original source belongs to the arrow, even over several assignments.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Input {
    pub at: Point,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Sink {
    Place(Slot),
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
    uses: Vec<Uses>,
    /// Candidate uses of this store, including resumed operands and
    /// stopping at destruction or reassignment. One slot may have several
    /// definitions on different ways through the same operation.
    readers:Vec<Vec<Input>>,
}

/// Follow the definition, including subplaces split out of aggregates.
/// This is the same frontier for an operand, a loan and a call receipt.
fn readers(g:&Graph,ops:&Operations,flow:&Flow,vars:&[Variable],steps:&[Step],temps:&Temporaries,uses:&[Uses])
    -> (Vec<Vec<Input>>,BTreeMap<Point,Vec<Way>>) {
    let mut readers=vec![vec![];steps.len()];
    let mut pending=BTreeMap::<Point,Vec<Way>>::new();
    for (s,access) in uses.iter().enumerate() {
        if !temps.hidden(&vars[s]) || access.inputs.is_empty() {continue}
        for &n in &access.stores {
            if steps[n].dest()!=Some(s) {continue}
            // Reaching a gap ends a leg. The two kinds of independent
            // temporary (drop or sole holder) have already stopped the
            // route at the store. A pending operand with no column of
            // its own resumes only if it is still present and live.
            g.through([n],Direction::Forward,|e| {
                if !ops.separates(e) {return true;}
                let value=flow.value(g,s,At::Along(e));
                if !value.stored || !value.whole() || !flow.live(s,g.edges[e].to) {return false;}
                pending.entry(n).or_default().push(e);
                true
            },|q| {
                if q==n || steps[q].check() {return true;}
                let mut stop=false;
                for (index,u) in steps[q].uses.iter().enumerate() {
                    if vars[u.slot].root()!=s {continue}
                    match u.op {
                        Operation::Begin|Operation::Close|Operation::Store if u.slot==s=>stop=true,
                        Operation::Drop if access.drops.contains(&q)=>stop=true,
                        Operation::Copy|Operation::Move|Operation::Borrow=>{
                            readers[n].push(Input {at:q,index});
                            stop|=u.op==Operation::Move && u.slot==s;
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

impl Index<'_> {
    fn consume(&self, via:&mut Vec<Input>,start:Input) -> Sink {
        let mut input=start;
        // The part of the current value that holds the original
        // operand. A whole-value copy carries the same component on.
        let mut path=vec![];
        loop {
            let n=input.at;
            let step=&self.steps[n];
            via.push(input);
            if step.call.is_some() {return Sink::Call(n);}
            if step.form==Form::Return {return Sink::Caller;}
            let Some(dst)=step.dest() else {return Sink::Read};
            if step.form==Form::Aggregate {
                let ordinal=step.uses[..input.index].iter()
                    .filter(|u|matches!(u.op,Operation::Move|Operation::Copy)).count();
                if let Some(part)=step.components.get(ordinal) {
                    path.splice(0..0,part.iter().cloned());
                    if let Some(next)=self.channel(n,dst,&mut path) {
                        if !via.contains(&next) {input=next;continue;}
                    }
                }
                return Sink::Component {at:n,of:dst};
            }
            if !matches!(step.form,Form::Assign|Form::Raw) {return Sink::Read;}
            if dst==0 {return Sink::Caller;}
            let Some(next)=self.channel(n,dst,&mut path) else {return self.stored(dst)};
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

    fn stored(&self,slot:Slot) -> Sink {
        let v=&self.vars[slot];
        if self.temporaries.hidden(v) {
            // A discarded value, or a value consumed by an operation
            // with no addressable destination. It has no second column.
            Sink::Value(slot)
        } else { Sink::Place(slot) }
    }
    fn through(&self,n:Point,slot:Slot) -> Option<Input> {self.channel(n,slot,&mut vec![])}

    fn channel(&self,store:Point,slot:Slot,path:&mut Vec<Part>) -> Option<Input> {
        let v=&self.vars[slot];
        if !self.temporaries.hidden(v) || v.parent.is_some() {return None;}
        // Looking at a discriminant or a length does not consume a
        // component. Follow its unique transfer, including a reborrow
        // of a projection through an intermediate reference.
        let mut take=None;
        for &input in &self.readers[store] {
            let op=self.steps[input.at].uses[input.index];
            let read=&self.vars[op.slot].key.projection;
            let (consumed,wrapped)=match op.op {
                Operation::Copy|Operation::Move if path.starts_with(read)=>(read.len(),false),
                Operation::Borrow if read.strip_prefix(&path[..]).is_some_and(|p|p.first()==Some(&Part::Deref))=>(path.len(),false),
                // &r keeps a reference to the whole scratch value.
                // Carry its component one dereference deeper. This is
                // different from reborrowing the referent with &*r.
                Operation::Borrow if path.starts_with(read) && self.vars[op.slot].ty.reference.is_some()=>(read.len(),true),
                _=>continue,
            };
            if take.replace((input,consumed,wrapped)).is_some() {return None}
        }
        let (input,consumed,wrapped)=take?;
        path.drain(..consumed);
        if wrapped {path.insert(0,Part::Deref);}
        Some(input)
    }

}

pub(super) fn analyze(g:&Graph,ops:&Operations,flow:&Flow,vars: &[Variable], steps: &[Step], drops: &BTreeMap<Point,Destruction>,
                      temporaries:&Temporaries) -> Routes {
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
    let idx = Index { vars, steps, uses, temporaries, readers };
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
    for (input,path) in &paths {
        if path.to != Sink::Caller { continue; }
        let u = steps[input.at].uses[input.index];
        let v = &vars[u.slot];
        if !matches!(u.op, Operation::Move | Operation::Copy | Operation::Borrow)
            || u.slot == 0 || temporaries.hidden(v) { continue; }
        forwarded.insert(path.via.last().unwrap().at);
    }
    for (n,step) in steps.iter().enumerate() {
        if step.call.is_some() && result[n] == Some(Sink::Caller) {
            forwarded.insert(destination[n].unwrap());
        }
    }
    Routes { uses:idx.uses, paths, pending, result, destination, forwarded, reborrowed }
}
