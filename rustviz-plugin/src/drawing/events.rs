//! One occurrence per operand, store or lifetime transition. A transfer
//! carries both endpoints. The occurrence is the input to both the
//! appearance table and the words layer.
use super::{explain::*, ledger::*};
use crate::checker::*;
use rustviz_words::{By,Duration,Event,Keeper,Located,Method,NonEmpty,Passage,Receipt,Then,To};
use rustviz_words::{Destruction as Disposal, ScopeDrop,Frequency as Rate,State as Status};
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
        Sink::Component {at,of:_} if t.steps[at].closure.is_some() => To::Capture(t.steps[at].closure.unwrap()),
        Sink::Component {of,..} => To::New {noun:t.vars[of].ty.noun.clone()},
        Sink::Read => unreachable!("an inspection has no destination"),
    };
    Located::new(terminal(t,r.to,n),to)
}

fn borrow(t:&Table,b:&Borrow,r:&Route) -> (By,Duration) {
    let mut then=Then::Made;
    let by=match r.to {
        Sink::Call(n) if t.source.loop_call(n) => By::ForLoop,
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
            if t.vars[of].temporary() {By::ThisLine}
            else if !b.through.is_empty() {By::Holder(Keeper(name(t,of)))}
            else {By::environment(t.steps[at].closure.unwrap(),name(t,of))},
        Sink::Component {of,..} if !t.temporaries.hidden(&t.vars[of]) => By::Holder(Keeper(name(t,of))),
        _ => By::ThisLine,
    };
    (by,Duration::Borrow {then,reborrow:!b.through.is_empty() || t.vars[b.place].behind_ref.is_some()})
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
        return e.state(e.site(t),Status::Guard {what});
    }
    match operand.op {
        Operation::Borrow => {
            let id=step.loan.expect("MIR Ref without its origin");
            let (b,loan)=t.delivered(id);
            let (by,duration)=borrow(t,b,r);
            let at=if r.to==Sink::Read { Tip::Column(b.into,n) } else { destination(t,r).at };
            e.event(t,Event::Transfer(Passage::Lend {
                from:Located::new(from,loan),to:Located::new(at,by),duration,
            }));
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
    if step.form==Form::Diverge || s==0 && v.ty.unit || v.static_address() {return;}
    if t.source.parameters.contains(&n) {
        return e.event(t,Event::Transfer(Passage::Parameter {
            from:Tip::Caller,to:Located::new(Tip::Column(s,n),name(t,s)),noun:noun(v),
        }));
    }
    let init=t.flow.certainty(&t.graph,s,At::Before(n));
    if step.invocation().is_some() && !v.ty.unit {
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
        let address=t.referent(v.root(),At::Before(n)).one();
        let (what,through)=if let Some(target)=address.filter(|&q|
            v.key.projection.len()==1 && !t.temporaries.hidden(&t.vars[q])) {
            (name(t,target),Some(base.name.clone()))
        } else {(name(t,s),None)};
        e.event(t,Event::Change {what,through});
    } else if s!=0 && init.whole() && v.ty.copy && v.ty.reference.is_none() {
        e.event(t,Event::Change {what:name(t,s),through:None});
    } else {e.event(t,Event::Store(receipt(t,s)));}
}

fn rate(t:&Table,c:&Cleanup,place:Slot,frequency:Frequency)->Option<Rate> {
    match frequency {
        Frequency::Never=>None,
        Frequency::Always=>Some(Rate::Always),
        Frequency::Sometimes=>Some(Rate::Conditional(t.value_choice(place,&c.inputs).unwrap())),
    }
}

fn destruction(t:&Table,id:usize,c:&Cleanup,joint:bool) -> Entry {
    let (s,frequency)=c.subject();
    let d=&t.destruction[&c.at];
    let mut e=Entry::new(Key::Cleanup(id),c.at,s);
    let v=&t.vars[s];
    let frequency=if joint {
        e.includes.push(Key::Member(id));
        c.frequency
    } else { frequency };
    let event=if d.replaced {
        let Some(frequency)=rate(t,c,s,frequency) else {return e};
        Event::Destruction(Disposal::Old {of:name(t,s),frequency})
    } else {
        let then=if c.in_parts && !joint {ScopeDrop::None} else {match frequency {
            Frequency::Always=>ScopeDrop::Dropped {
                noun:if joint {t.vars[c.place].ty.spelling.clone()} else {noun(v)},
            },
            Frequency::Sometimes=>{
                let target=if joint {c.place} else {s};
                ScopeDrop::IfPresent(t.value_choice(target,&c.inputs).unwrap())
            }
            Frequency::Never=>{
                let Some(lines)=NonEmpty::collect(rows(t,&c.lost)) else {return e};
                ScopeDrop::Moved {lines}
            }
        }};
        Event::Leaves {what:t.scope_name(s).unwrap(),then}
    };
    e.event(t,event);
    e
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
                e.state(e.site(t),Status::Empty {what:name(t,s),may:rustviz_words::Certainty::Certain});
            }
        }
        // A reference's visible lifetime ends with its last use.
        // StorageDead still has its inventory entry, but neither
        // consumes a reference nor ends any of its active loans.
        Operation::Close => {
            if let Some(what)=t.scope_end(s,At::Before(n)) {
                e.event(t,Event::Leaves {what,then:ScopeDrop::None});
            }
        }
        Operation::Store => store(t,n,s,&mut e),
        Operation::Drop => e.includes.push(Key::Drop(n)),
        Operation::Move if step.form==Form::Return && v.storage==Storage::Return => {}
        Operation::Mention|Operation::Check => {}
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
        [l] if reason.unused_after && reason.drop.is_none() && !t.vars[*l].temporary() => Some(Keeper(name(t,*l))),
        _ => None,
    };
    let branch=reason.branch;
    let edge=r.edge.filter(|_|!r.certain);
    let site=edge.map_or_else(||e.site(t),|w|crossing(t,e.fact,w));
    let at=site.at;
    let loan=t.loan(b.id).unwrap();
    let ending=match reason.last.as_slice() {
        [from] if *from!=s => Event::Transfer(Passage::Back {
            from:Located::new(Tip::Column(*from,at),last),to:Located::new(Tip::Column(s,at),loan),branch,
        }),
        _=>Event::End {last,loan,branch},
    };
    e.facts.push(event(t,site,ending));
    e
}

pub(super) fn collect(t:&Table) -> Ledger<Complete> {
    let mut entries=vec![];
    let mut arguments=BTreeSet::new();
    for (s,v) in t.vars.iter().enumerate() {
        if v.parent.is_none() && v.storage==Storage::Argument || v.captured==Some(s) ||
            v.static_item() && v.written.is_none() {
            let mut e=Entry::new(Key::Entry(s),0,s);
            let mut site=e.site(t);
            site.row=t.source.first;
            if v.storage==Storage::Argument {
                arguments.insert(s);
                e.facts.push(event(t,site,Event::Transfer(Passage::Parameter {
                    from:Tip::Caller,to:Located::new(Tip::Column(s,0),name(t,s)),noun:noun(v),
                })));
            } else {e.state(site,captured(t,s));}
            entries.push(e);
        }
    }
    for (n,step) in t.steps.iter().enumerate() {
        for index in 0..step.uses.len() {entries.push(access(t,Input {at:n,index}));}
        if step.form==Form::Return {
            for &s in &arguments {
                if t.routes.uses[s].closes.is_empty() {
                    let Some(what)=t.scope_end(s,At::Before(n)) else {continue};
                    let mut e=Entry::new(Key::Scope(n,s),n,s);
                    e.event(t,Event::Leaves {what,then:ScopeDrop::None});
                    entries.push(e);
                }
            }
        }
    }
    // A part takes its own column only if the program already
    // uses it. A destruction by itself does not introduce a column.
    // A prefix in a written access is itself a use of that field.
    // For p.left.name this includes p.left, never its siblings.
    let members=entries.iter().filter(|e|!e.facts.is_empty())
        .flat_map(|e|std::iter::successors(Some(e.slot),|&s|t.vars[s].parent))
        .map(|s|super::plan::owner(t,s)).collect::<std::collections::BTreeSet<_>>();
    let shared=t.common_fate(&members);
    for (id,c) in t.cleanup.iter().enumerate() {
        let joint=shared.contains(&id);
        entries.push(destruction(t,id,c,joint));
        if c.member && !joint {
            let s=c.place;
            let column=if members.contains(&s) || t.vars[s].captured==Some(s) {s} else {c.subject().0};
            let mut e=Entry::new(Key::Member(id),c.at,column);
            let frequency=rate(t,c,s,c.frequency).unwrap();
            let ty=if column==s {noun(&t.vars[s])} else {t.vars[s].ty.spelling.clone()};
            e.event(t,Event::Destruction(Disposal::Part {of:name(t,s),noun:ty,frequency}));
            entries.push(e);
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
