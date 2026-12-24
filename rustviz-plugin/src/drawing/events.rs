//! One occurrence per operand, store or lifetime transition. A transfer
//! carries both endpoints. The occurrence is the input to both the
//! appearance table and the words layer.
use super::{explain::*, ledger::*};
use crate::checker::*;
use rustviz_words::{By,Duration,Event,Keeper,Located,Method,NonEmpty,Passage,Receipt,Then,To};
use rustviz_words::{Destruction as Disposal,Frequency as Rate,State as Status};
use std::collections::BTreeSet;

fn terminal(t:&Table, mut sink:Sink, mut n:Point) -> Tip {
    let mut visited=BTreeSet::new();
    loop {
        match sink {
            Sink::Place(0)|Sink::Caller => return Tip::Caller,
            Sink::Place(s)|Sink::Value(s) => return Tip::Column(s,n),
            Sink::Call(f) => return Tip::Call(f),
            Sink::Component {at,of} => {
                if !visited.insert(at) {return Tip::Column(of,at);}
                sink=t.routes.result[at].expect("aggregate has destination");
                if sink==Sink::Read {return Tip::Column(of,at);}
                n=t.routes.destination[at].unwrap();
            }
            Sink::Read => return Tip::Column(t.steps[n].dest().expect("computed value"),n),
        }
    }
}

fn destination(t:&Table,r:&Route) -> Located<Tip,To> {
    let n=r.via.last().unwrap().at;
    let to=match r.to {
        Sink::Value(s) => To::New {noun:t.vars[s].ty.noun.clone()},
        Sink::Caller => To::Place("the caller".into()),
        Sink::Call(f) => To::Into(call_name(t,f)),
        Sink::Place(s) => To::Place(name(t,s)),
        Sink::Component {of,..} if t.vars[of].temporary() && !t.temporaries.hidden(&t.vars[of]) =>
            To::Place(name(t,of)),
        Sink::Component {at,of:_} if t.steps[at].closure.is_some() => To::Into("the closure".into()),
        Sink::Component {of,..} => To::New {noun:t.vars[of].ty.noun.clone()},
        Sink::Read => unreachable!("an inspection has no destination"),
    };
    Located::new(terminal(t,r.to,n),to)
}

fn borrow(t:&Table,b:&Borrow,r:&Route) -> (By,Duration) {
    let mut then=Then::Made;
    let by=match r.to {
        Sink::Call(n) if t.source.sites[n].generated==Written::For => By::ForLoop,
        Sink::Call(n) => {
            let by=By::Call(call_name(t,n));
            if t.limits.read_during.contains(&b.id) && b.two_phase && b.activation.is_some() &&
                t.vars[b.place].behind_ref.is_none() && t.vars[b.place].ty.regions.is_empty() {
                return (by,Duration::Reserved);
            }
            if t.limits.contained.get(&b.id)==Some(&n) {then=Then::OnlyHere;}
            else if let Some(Sink::Place(s))=t.routes.result[n] {
                if !t.vars[s].temporary() {then=Then::For(vec![Keeper(name(t,s))]);}
            }
            by
        }
        Sink::Caller|Sink::Component {of:0,..} => By::Holder(Keeper("the caller".into())),
        Sink::Place(s) if !t.temporaries.hidden(&t.vars[s]) => By::Holder(Keeper(name(t,s))),
        Sink::Component {at,of} if t.steps[at].closure.is_some() =>
            if t.vars[of].temporary() {By::ThisLine} else {By::Closure(name(t,of))},
        Sink::Component {of,..} if !t.temporaries.hidden(&t.vars[of]) => By::Holder(Keeper(name(t,of))),
        _ => By::ThisLine,
    };
    (by,Duration::Borrow {then,reborrow:t.vars[b.place].behind_ref.is_some()})
}

fn transfer(t:&Table,i:Input,e:&mut Entry) {
    let n=i.at;
    let operand=t.operand(i);
    let s=operand.slot;
    let step=&t.steps[n];
    let r=&t.routes.paths[&i];
    let what=name(t,s);
    let from=Tip::Column(s,n);
    if operand.op==Operation::Inspect && step.loan.is_some_and(|l|t.borrows[l].guard.is_some()) {
        return e.event(t,Event::Guard {what});
    }
    match operand.op {
        Operation::Borrow => {
            let id=step.loan.expect("MIR Ref without its origin");
            let b=&t.borrows[id];
            let loan=t.loan(id).unwrap();
            let (by,duration)=borrow(t,b,r);
            let at=if r.to==Sink::Read { Tip::Column(b.into,n) } else { destination(t,r).at };
            e.event(t,Event::Transfer(Passage::Lend {
                from:Located::new(from,loan.clone()),to:Located::new(at,by),duration,
            }));
            if let Some(&i)=t.limits.future[n].get(&id).and_then(|es|es.first().filter(|_|es.len()==1)) {
                let reason=&t.limits.ends[i];
                if reason.by_drop && t.relations.ends[i].certain {
                    if let [holder]=reason.last[..] {
                        let line=t.source.sites[t.relations.ends[i].at].row;
                        e.event(t,Event::UntilDrop {loan,holder:Keeper(name(t,holder)),line});
                    }
                }
            }
        }
        Operation::Address => {
            // A raw address can be passed or packed immediately. A
            // scratch local only serves to carry it to that operation.
            let pointer=match if r.to==Sink::Read { Tip::Column(step.dest().unwrap(),n) } else { terminal(t,r.to,r.via.last().unwrap().at) } {
                Tip::Call(f)=>call_name(t,f).into(),
                Tip::Caller=>"the caller".into(),
                Tip::Column(p,_) if !t.temporaries.hidden(&t.vars[p])=>name(t,p),
                Tip::Column(..)=>"this line".into(),
                Tip::Expression=>unreachable!("expressions are sources"),
            };
            e.event(t,Event::Address {pointer,target:what});
        }
        Operation::Copy|Operation::Move if r.to!=Sink::Read => {
            let method=if operand.op==Operation::Copy {Method::Copy} else {Method::Move};
            e.event(t,Event::Transfer(Passage::Give {from:Located::new(from,what),to:destination(t,r),method}));
        }
        Operation::Read|Operation::Inspect|Operation::Move|Operation::Copy =>
            e.event(t,Event::Inspect {what,discriminant:step.form==Form::Test}),
        Operation::Begin|Operation::Close|Operation::Mention|Operation::Check|Operation::Store|Operation::Drop =>
            unreachable!("expected an input"),
    }
}

fn receipt(t:&Table,s:Slot) -> Receipt {
    let v=&t.vars[s];
    if s==0 {Receipt::Caller {noun:noun(v)}}
    else {Receipt::Into {what:name(t,s),noun:noun(v)}}
}

fn store(t:&Table,n:Point,s:Slot,e:&mut Entry) {
    let v=&t.vars[s];
    let step=&t.steps[n];
    if step.form==Form::Diverge || s==0 && v.ty.unit {return;}
    let init=t.flow.value(&t.graph,s,At::Before(n));
    if step.call.is_some() && !v.ty.unit {
        let target=match t.routes.result[n] {
            Some(Sink::Read|Sink::Value(_))|None => Tip::Column(s,n),
            Some(end) => terminal(t,end,t.routes.destination[n].unwrap()),
        };
        let arrival=match target {
            Tip::Column(dest,_) if !t.temporaries.hidden(&t.vars[dest]) => receipt(t,dest),
            Tip::Caller => receipt(t,0),
            Tip::Expression => unreachable!("a return expression is a source"),
            Tip::Column(..)|Tip::Call(_) => Receipt::Temporary {of:call_name(t,n),noun:noun(v)},
        };
        let method=if v.ty.copy {Method::Copy} else {Method::Move};
        e.event(t,Event::Transfer(Passage::Result {from:Tip::Call(n),to:Located::new(target,arrival),method}));
    } else if s == 0 {
        // For a forwarded value the source operation already delivers
        // this exact store. A freshly computed result leaves directly
        // from the expression, without a variable column.
        if !t.routes.forwarded.contains(&n) {
            let method = if v.ty.copy { Method::Copy } else { Method::Move };
            e.event(t, Event::Transfer(Passage::Result {
                from: Tip::Expression, to: Located::new(Tip::Caller, receipt(t,s)), method,
            }));
        }
    } else if v.behind_ref.is_some() {
        let base=&t.vars[v.root()];
        let address=t.reaching.get(&t.graph,At::Before(n)).target(&base.key);
        let (what,through)=if let Some(target)=address.filter(|&q|
            v.key.projection.len()==1 && !t.temporaries.hidden(&t.vars[q])) {
            (name(t,target),Some(base.name.clone()))
        } else {(name(t,s),None)};
        e.event(t,Event::Change {what,through});
    } else if s!=0 && init.whole() && v.ty.copy && v.ty.reference.is_none() {
        e.event(t,Event::Change {what:name(t,s),through:None});
    } else {e.event(t,Event::Store(receipt(t,s)));}
}

fn destruction(t:&Table,n:Point,d:&Destruction,e:&mut Entry) {
    e.includes.push(Key::Drop(n));
    let s=d.place;
    let v=&t.vars[s];
    let effect=match (d.replaced,d.frequency) {
        (true,Frequency::Never) => return,
        (true,f) => Disposal::Old {of:name(t,s),frequency:if f==Frequency::Always {Rate::Always} else {Rate::Conditional}},
        (false,Frequency::Always) => {
            let part=d.parts.first().copied().filter(|_|d.parts.len()==1).unwrap_or(s);
            let noun=if d.destructor && v.ty.is_box && d.parts.is_empty() {"allocation".into()} else {noun(&t.vars[part])};
            Disposal::Dropped {noun}
        }
        (false,Frequency::Sometimes) => Disposal::IfPresent,
        (false,Frequency::Never) => {
            let before=t.state(s,At::Before(n));
            if before.value.present {return;}
            let Some(lines)=NonEmpty::collect(rows(t,&before.lost)) else {return};
            Disposal::Moved {lines}
        }
    };
    e.event(t,Event::Destruction(effect));
}

fn access(t:&Table,i:Input) -> Entry {
    let n=i.at;
    let step=&t.steps[n];
    let u=t.operand(i);
    let s=u.slot;
    let v=&t.vars[s];
    let mut e=Entry::new(Key::Access(i),n,s);
    if step.check() {return e;}
    match u.op {
        Operation::Begin => {
            if t.source.bindings.get(&s).is_some_and(|b| b.uninitialized) {
                e.state(e.site(t),Status::Empty {what:name(t,s),may:false});
            }
        }
        // A reference's visible lifetime ends with its last use.
        // StorageDead still has its inventory entry, but neither
        // consumes a reference nor ends any of its active loans.
        Operation::Close if v.ty.reference.is_none() && t.flow.value(&t.graph,s,At::Before(n)).stored =>
            e.event(t,Event::Leaves {what:name(t,s)}),
        Operation::Store => store(t,n,s,&mut e),
        Operation::Drop => destruction(t,n,&t.destruction[&n],&mut e),
        Operation::Move if step.form==Form::Return && v.storage==Storage::Return => {}
        Operation::Close|Operation::Mention|Operation::Check => {}
        Operation::Borrow|Operation::Address|Operation::Copy|Operation::Move|Operation::Read|Operation::Inspect =>
            transfer(t,i,&mut e),
    }
    e
}

fn end(t:&Table,i:usize,r:&Release) -> Entry {
    let b=&t.borrows[r.loan];
    let s=b.place;
    let n=r.at;
    let mut e=Entry::new(Key::End(i),n,s);
    if b.source!=Source::Reference || b.guard.is_some() || b.made==t.graph.at(n) {return e;}
    if !b.tracked || t.limits.contained.contains_key(&b.id) {return e;}
    let reason=&t.limits.ends[i];
    let last=match reason.last.as_slice() {
        [l] if reason.unused_after && !reason.by_drop && !t.vars[*l].temporary() => Some(Keeper(name(t,*l))),
        _ => None,
    };
    let branch=!r.certain && !t.expansions.continues(&t.graph,r.at);
    let edge=r.edge.filter(|_|!r.certain);
    let site=edge.map_or_else(||e.site(t),|w|Evidence::crossing(t,e.fact,w));
    let at=site.at;
    let loan=t.loan(b.id).unwrap();
    let event=match reason.last.as_slice() {
        [from] if *from!=s && !t.vars[*from].temporary() => Event::Transfer(Passage::Back {
            from:Located::new(Tip::Column(*from,at),last),to:Located::new(Tip::Column(s,at),loan),branch,
        }),
        _=>Event::End {last,loan,branch},
    };
    e.facts.push(site.event(t,event));
    e
}

pub(super) fn collect(t:&Table) -> Ledger<Complete> {
    let mut entries=vec![];
    let mut arguments=BTreeSet::new();
    for (s,v) in t.vars.iter().enumerate() {
        if v.parent.is_none() && matches!(v.storage,Storage::Argument|Storage::Static) || v.captured==Some(s) {
            let mut e=Entry::new(Key::Entry(s),0,s);
            let mut site=e.site(t);
            site.row=t.source.first;
            if v.storage==Storage::Argument {
                arguments.insert(s);
                e.facts.push(site.event(t,Event::Transfer(Passage::Parameter {
                    from:Tip::Caller,to:Located::new(Tip::Column(s,0),name(t,s)),noun:noun(v),
                })));
            } else {e.state(site,Status::Held {what:name(t,s),owns:v.ty.needs_drop,noun:noun(v)});}
            entries.push(e);
        }
    }
    for (n,step) in t.steps.iter().enumerate() {
        for index in 0..step.uses.len() {entries.push(access(t,Input {at:n,index}));}
        if step.form==Form::Return {
            for &s in &arguments {
                if t.vars[s].ty.reference.is_none() && t.routes.uses[s].closes.is_empty() {
                    let mut e=Entry::new(Key::Scope(n,s),n,s);
                    e.event(t,Event::Leaves {what:name(t,s)});
                    entries.push(e);
                }
            }
        }
    }
    for (i,d) in t.detached.iter().enumerate() {
        for (k,u) in d.step.uses.iter().enumerate() {entries.push(Entry::new(Key::OffGraph(i,k),0,u.slot));}
    }
    for b in &t.borrows {
        let mut e=Entry::new(Key::Issue(b.id),t.graph.id(b.made).unwrap_or(0),b.place);
        if let Some(input)=t.expansions.reads.get(&b.id) {
            e.at=input.at;
            e.event(t,Event::Inspect{ what:name(t,b.place),discriminant:false });
        }
        entries.push(e);
    }
    for (i,r) in t.relations.ends.iter().enumerate() {entries.push(end(t,i,r));}
    for (i,f) in t.saved.iter().enumerate() {
        entries.push(Entry::new(Key::Saved(i), f.at.unwrap_or(0),f.place.unwrap_or(0)));
    }
    Ledger::new(entries)
}
