//! One occurrence per operand, store or lifetime transition. A transfer
//! carries both endpoints. The occurrence is the input to both the
//! appearance table and the words layer.
use super::{explain::*, ledger::*};
use crate::checker::*;
use rustviz_words::{Arrival,Assignment,Passing,How,By,Duration,Event,Keeper,Located,Method,Name,NonEmpty,Passage,Receipt,Then,To};
use rustviz_words::{Destruction as Disposal, ScopeDrop,Frequency as Rate,State as Status};
use std::collections::BTreeSet;

fn terminal(t:&Table, mut sink:Sink, mut n:Point) -> Tip {
    let mut visited=BTreeSet::new();
    loop {
        match sink {
            Sink::Caller => return Tip::Caller,
            Sink::Place(s)|Sink::Target(s)|Sink::Value(s) => return Tip::Column(s,n),
            Sink::Call(f) => return Tip::Call(f),
            Sink::Component {at,of} => {
                if !visited.insert(at) {return Tip::Column(of,at);}
                sink=t.routes.result(at).expect("aggregate has destination");
                if sink==Sink::Read {return Tip::Column(of,at);}
                n=t.routes.destination(at).unwrap();
            }
            Sink::Read => return Tip::Column(t.steps[n].dest().expect("computed value"),n),
        }
    }
}

fn destination(t:&Table,r:&Route) -> Arrival<Tip,To> {
    let n=r.via.last().unwrap().at;
    let to=match r.to {
        Sink::Target(s) => To::Place(t.source.write_targets[&s].clone()),
        Sink::Value(s) => To::New {noun:t.vars[s].ty.noun.clone()},
        Sink::Caller => To::Caller,
        Sink::Call(f) => To::Into(call_name(t,f)),
        Sink::Place(s) => To::Place(name(t,s)),
        Sink::Component {of,..} if t.vars[of].temporary() && !t.temporaries.hidden(&t.vars[of]) =>
            To::Place(name(t,of)),
        Sink::Component {at,of:_} if t.steps[at].closure.is_some() => To::Capture(t.steps[at].closure.unwrap()),
        Sink::Component {of,..} => To::New {noun:t.vars[of].ty.noun.clone()},
        Sink::Read => unreachable!("an inspection has no destination"),
    };
    let tip=terminal(t,r.to,n);
    let receiver=match r.to {
        Sink::Component {at,of}=>Tip::Column(of,at),
        _=>tip,
    };
    Arrival::via(tip,receiver,to)
}

fn borrow(t:&Table,b:&Borrow,r:&Route) -> (By,Duration) {
    let mut then=Then::Made;
    let by=match r.to {
        Sink::Call(n) if t.source.loop_call(n) => By::ForLoop,
        Sink::Call(n) => {
            let by=By::Call(call_name(t,n));
            match t.limits.calls.get(&b.id) {
                Some(CallLimit::Reservation)=>return (by,Duration::Reserved),
                Some(&CallLimit::Within{call,returns}) if call==n=>{
                    then=if returns {Then::OnlyHere} else {Then::NoReturn};
                }
                _=>if let Some(Sink::Place(s))=t.routes.result(n) {
                    if !t.vars[s].temporary() {then=Then::For(vec![Keeper(name(t,s))]);}
                }
            }
            by
        }
        Sink::Caller => By::Holder(Keeper(Name::caller())),
        Sink::Component {of,..} if t.vars[of].returns_to_caller() => By::Holder(Keeper(Name::caller())),
        Sink::Place(s) if !t.temporaries.hidden(&t.vars[s]) => By::Holder(Keeper(name(t,s))),
        Sink::Component {at,of} if t.steps[at].closure.is_some() =>
            if t.vars[of].temporary() {By::ThisLine}
            else if !b.through.is_empty() {By::Holder(Keeper(name(t,of)))}
            else {By::environment(t.steps[at].closure.unwrap(),name(t,of))},
        Sink::Component {of,..} if !t.temporaries.hidden(&t.vars[of]) => By::Holder(Keeper(name(t,of))),
        _ => By::ThisLine,
    };
    (by,Duration::Borrow {then,shared:t.shared_again(b.id),reborrow:!b.through.is_empty() || t.vars[b.place].behind_source_ref})
}

fn combine_by(items: Vec<By>) -> By {
    let mut distinct = Vec::new();
    for by in items {
        if !distinct.contains(&by) { distinct.push(by); }
    }
    if distinct.len() <= 1 {
        return distinct.pop().unwrap_or(By::ThisLine);
    }
    let mut keepers = Vec::new();
    for by in &distinct {
        match by {
            By::Holder(k) => if !keepers.contains(k) { keepers.push(k.clone()); },
            By::Holders(ks) => for k in ks.as_slice() {
                if !keepers.contains(k) { keepers.push(k.clone()); }
            },
            By::Call(f) => {
                let k = Keeper(f.clone().into());
                if !keepers.contains(&k) { keepers.push(k); }
            }
            By::Closure(c) | By::AsyncBlock(c) => {
                let k = Keeper(c.clone());
                if !keepers.contains(&k) { keepers.push(k); }
            }
            By::ForLoop => {
                let k = Keeper(Name::loop_name(None,1));
                if !keepers.contains(&k) { keepers.push(k); }
            }
            By::ThisLine => {}
        }
    }
    match keepers.len() {
        0 => By::ThisLine,
        1 => distinct.into_iter().find(|b| !matches!(b, By::ThisLine)).unwrap_or(By::ThisLine),
        _ => By::Holders(NonEmpty::collect(keepers).unwrap()),
    }
}

/// Both ends use the same loan and final permission. A reference
/// variable can lend either its slot or the place it points to.
struct LoanTransfer {
    loan:rustviz_words::Loan,
    by:By,
    receiver:Tip,
    duration:Duration,
    tips:Vec<Tip>,
}

fn loan_transfer(t: &Table, i: Input) -> LoanTransfer {
    let n = i.at;
    let (b,loan)=t.delivered(t.steps[n].loan.expect("MIR Ref without its origin"));
    let routes = &t.routes.paths[&i];
    let mut bys = Vec::with_capacity(routes.len());
    let mut tips = Vec::with_capacity(routes.len());
    let mut duration = None;
    let made=Tip::Column(b.into,n);
    let mut receiver=None;
    for r in routes {
        let (by, dur) = borrow(t, b, r);
        let (at,receives)=if r.to==Sink::Read {(made,made)} else {
            let dest=destination(t,r);
            (dest.at,dest.delivered.receiver)
        };
        // Anonymous loans and loans for a call begin at evaluation
        // of this argument, even if another argument exits early.
        let here=match by {
            By::ThisLine|By::Call(_)|By::ForLoop=>made,
            _=>receives,
        };
        receiver.get_or_insert(here);
        bys.push(by);
        if !tips.contains(&at) { tips.push(at); }
        if duration.is_none() { duration = Some(dur); }
    }
    // Keep any call tip first so the dot's serialized Passage::Lend matches its call sign's key.
    tips.sort_by_key(|tip| !matches!(tip, Tip::Call(_)));
    let by = combine_by(bys);
    let reborrow = !b.through.is_empty() || t.vars[b.place].behind_source_ref;
    let duration = if matches!(by, By::Holders(_)) {
        Duration::Borrow { then: Then::Made, shared:t.shared_again(b.id), reborrow }
    } else {
        duration.unwrap_or(Duration::Borrow { then: Then::Made, shared:t.shared_again(b.id), reborrow })
    };
    LoanTransfer { loan,by,receiver:receiver.unwrap_or(made),duration,tips }
}

pub(super) fn route_tip(t:&Table,r:&Route) -> Tip {
    terminal(t,r.to,r.via.last().unwrap().at)
}

fn operand_name(t:&Table,i:Input)->Name {
    let source=name(t,t.operand(i).slot);
    if t.routes.previous.contains(&i) {source.old_value()} else {source}
}

fn transfer(t:&Table,i:Input,e:&mut Entry) {
    let n=i.at;
    let operand=t.operand(i);
    let s=operand.slot;
    let step=&t.steps[n];
    let routes=&t.routes.paths[&i];
    let what=operand_name(t,i);
    let from=Tip::Column(s,n);
    if operand.op==Operation::Inspect && step.loan.is_some_and(|l|t.borrows[l].guard.is_some()) {
        return e.state(e.site(t),Status::Guard {what,read_only:false});
    }
    match operand.op {
        Operation::Borrow => {
            let LoanTransfer {loan,by,receiver,duration,mut tips}=loan_transfer(t,i);
            if let Some(first)=tips.first().copied() {
                let also=tips.split_off(1);
                e.event(t,Event::Transfer(Passage::Lend {
                    from:Located::new(from,loan),to:Arrival::via(first,receiver,by),also,duration,
                }));
            }
        }
        Operation::Address => {
            // A raw address can be passed or packed immediately. A
            // scratch local only serves to carry it to that operation.
            for r in routes {
                let pointer=match if r.to==Sink::Read { Tip::Column(step.dest().unwrap(),n) } else { terminal(t,r.to,r.via.last().unwrap().at) } {
                    Tip::Call(f)=>call_name(t,f).into(),
                    Tip::Caller=>Name::caller(),
                    Tip::Column(p,_) if !t.temporaries.hidden(&t.vars[p])=>name(t,p),
                    Tip::Column(..)=>"this line".into(),
                    Tip::Expression=>unreachable!("expressions are sources"),
                };
                e.event(t,Event::Address {pointer,target:what.clone()});
            }
        }
        Operation::Copy|Operation::Move if routes.iter().any(|r| r.to!=Sink::Read) => {
            let method=if operand.op==Operation::Copy {Method::Copy} else {Method::Move};
            for r in routes {
                if r.to==Sink::Read { continue; }
                e.event(t,Event::Transfer(Passage::Give {from:Located::new(from,what.clone()),to:destination(t,r),method}));
            }
        }
        Operation::Read|Operation::Inspect|Operation::Move|Operation::Copy =>
            e.event(t,Event::Inspect {what,discriminant:step.form==Form::Test}),
        Operation::Begin|Operation::Close|Operation::Mention|Operation::Check|Operation::Store|Operation::Drop =>
            unreachable!("expected an input"),
    }
}

fn passing(v:&Variable)->Passing {
    if v.ty.reference==Some(How::Mutable) {Passing::MutableReference}
    else if v.ty.copy {Passing::Copy}
    else {Passing::Move}
}

pub(super) fn copied(t:&Table,input:Input,what:Name)->Receipt {
    Receipt::Copied {from:operand_name(t,input),what}
}

fn receipt(t:&Table,s:Slot,supply:Supplier)->Receipt {
    let v=&t.vars[s];
    let producer=match supply {
        Supplier::Call(Product {call,output:Output::Whole}) if !v.ty.copy=>Some(call_name(t,call)),
        _=>None,
    };
    let noun=noun(v);
    if v.returns_to_caller() {return Receipt::Caller {noun,producer}}
    let what=name(t,s);
    let mut assignment=Assignment::Value;
    let part=match supply {
        Supplier::Operand(i)=>Some((i,t.routes.previous.contains(&i))),
        Supplier::Call(Product {output:Output::Part(i),..}) if v.ty.reference.is_none()=>Some((i,true)),
        _=>None,
    };
    if let Some((i,show_copy))=part {
        let read=t.operand(i);
        if read.op==Operation::Move && !t.vars[read.slot].ty.copy {
            return Receipt::Moved {from:operand_name(t,i),what};
        }
        if show_copy && matches!(read.op,Operation::Move|Operation::Copy) {
            return copied(t,i,what);
        }
    }
    if let Some(how)=v.ty.reference {
        match supply {
            Supplier::Reborrow(input,id)=>{
                let target=operand_name(t,input).pointed_to();
                if let Some(loan)=t.reloan(id,target) {
                    return Receipt::Borrow {by:By::Holder(Keeper(what)),loan,reborrow:true};
                }
            }
            Supplier::Literal(_)=>assignment=Assignment::StringLiteral,
            Supplier::Reference(i)=>{
                let LoanTransfer {loan,by,duration,..}=loan_transfer(t,i);
                if let Duration::Borrow {reborrow,shared,..}=duration {
                    let by=if matches!(by,By::Holders(_)) {by} else {By::Holder(Keeper(what))};
                    return Receipt::Borrow {by,reborrow:reborrow || shared.is_some(),loan:shared.unwrap_or(loan)};
                }
            }
            Supplier::Call(Product{call:n,..})=>{
                let mut names=vec![];
                for loan in t.supplied_loans(n) {
                    if !names.contains(loan.what()) {names.push(loan.what().clone());}
                }
                if let Some(lenders)=NonEmpty::collect(names) {assignment=Assignment::Reference {how,lenders};}
                else if let Some(f)=producer {assignment=Assignment::Produced(f);}
            }
            Supplier::Operand(_)|Supplier::InPlace=>{}
        }
    } else if let Some(f)=producer {assignment=Assignment::Produced(f);}
    Receipt::Into {what,noun,supply:assignment}
}

fn product_piece(t:&Table,p:Product)->Option<rustviz_page::plan::Piece> {
    let span=match p.output {
        Output::Part(i)=>t.source.operand(i.at),
        Output::Converted(n)=>t.source.sites[n].span,
        Output::Whole=>t.steps[p.call].invocation()?.expression,
    };
    t.source.piece(span,false)
}

fn received(t:&Table,e:&mut Entry) {
    for &supply in t.routes.suppliers(e.at,e.slot) {
        let mut site=e.site(t);
        // A store shared by several suppliers retains each expression.
        // A constant in the aggregate itself already has its field span.
        let at=match supply {
            Supplier::Call(product)=>product.at(),
            Supplier::Literal(n)=>n,
            Supplier::Operand(i)=>{
                if t.operand(i).op==Operation::Copy {site.copied=Some(i);}
                i.at
            }
            Supplier::Reference(i)|Supplier::Reborrow(i,_)=>i.at,
            Supplier::InPlace=>e.at,
        };
        if at!=e.at {
            site.supplier=Some(at);
            site.piece=match supply {
                Supplier::Operand(i)=>written(t,Key::Access(i),at),
                Supplier::Call(p)=>product_piece(t,p),
                _=>t.source.piece(t.source.sites[at].span,false),
            };
        }
        e.facts.push(event(t,site,Event::Store(receipt(t,e.slot,supply))));
    }
}

fn result_transfer(t:&Table,n:Point,s:Slot,route:&Route,e:&mut Entry) {
    let target=match route.to {
        Sink::Read|Sink::Target(_)|Sink::Value(_) => Tip::Column(s,n),
        end => terminal(t,end,route.at(n)),
    };
    let product=route.product(n);
    let dv=&t.vars[route.delivered(&t.steps,s)];
    let method=if dv.ty.copy {Method::Copy} else {Method::Move};
    let arrival=match route.to {
        Sink::Component { at, of } => {
            let what=t.steps[at].closure.map_or_else(
                || Name::new_value(&t.vars[of].ty.noun),
                rustviz_words::Environment::name,
            );
            let part=match product.output {
                Output::Part(i)=>Some(operand_name(t,i)),
                Output::Converted(q)=>t.steps[q].call.as_ref().unwrap().success.as_deref()
                    .map(|variant|Name::from(variant).inside()),
                Output::Whole=>None,
            };
            match (part,method) {
                (Some(from),Method::Copy)=>Receipt::Copied {from,what},
                (Some(from),Method::Move)=>Receipt::Moved {from,what},
                (None,method)=>Receipt::Into {what,noun:noun(dv),supply:match method {
                    Method::Copy=>Assignment::Copied(call_name(t,n)),
                    Method::Move=>Assignment::Produced(call_name(t,n)),
                }},
            }
        }
        _ => {
            let supply=Supplier::Call(product);
            match target {
                Tip::Column(dest,_) if !t.temporaries.hidden(&t.vars[dest]) => receipt(t,dest,supply),
                Tip::Caller => receipt(t,0,supply),
                Tip::Expression => unreachable!("a return expression is a source"),
                Tip::Column(..)|Tip::Call(_) => Receipt::Temporary {of:call_name(t,n),noun:noun(dv)},
            }
        }
    };
    let receiver=match route.to {
        Sink::Component {at,of}=>Tip::Column(of,at),
        _ if matches!(arrival,Receipt::Temporary {..})=>Tip::Column(s,n),
        _=>target,
    };
    let mut to=Arrival::via(target,receiver,arrival);
    if let Output::Part(i)=product.output {
        to=to.selected(Tip::Column(t.operand(i).slot,i.at));
    }
    let mut site=e.site(t);
    site.piece=product_piece(t,product);
    let result=Passage::Result {from:Tip::Call(n),to,method};
    e.facts.push(event(t,site,Event::Transfer(result)));
}

fn store(t:&Table,n:Point,s:Slot,e:&mut Entry) {
    let v=&t.vars[s];
    let step=&t.steps[n];
    if step.form==Form::Diverge || v.returns_to_caller() && v.ty.unit || v.static_address() {return;}
    if t.source.parameters.contains(&n) {
        return e.event(t,Event::Transfer(Passage::Parameter {
            passing:passing(v),from:Tip::Caller,to:Located::new(Tip::Column(s,n),name(t,s)),noun:noun(v),
        }));
    }
    if step.invocation().is_some() && !v.ty.unit {
        let rs=&t.routes.results[n];
        if rs.len()==1 {
            result_transfer(t,n,s,&rs[0],e);
        } else if rs.is_empty() {
            let fallback=Route::new(vec![],Sink::Value(s));
            result_transfer(t,n,s,&fallback,e);
        }
    } else if v.returns_to_caller() {
        // For a forwarded value the source operation already delivers
        // this exact store. A freshly computed result leaves directly
        // from the expression, without a variable column.
        if !t.routes.forwarded.contains(&n) {
            let method = if v.ty.copy { Method::Copy } else { Method::Move };
            e.event(t, Event::Transfer(Passage::Result {
                from: Tip::Expression, to: Arrival::new(Tip::Caller, receipt(t,s,Supplier::InPlace)), method,
            }));
        }
    } else if v.storage==Storage::Indirect {
        received(t,e);
    } else if v.behind_ref.is_some() {
        let base=&t.vars[v.root()];
        let address=t.referent(v.root(),At::Before(n)).one();
        if let Some(target)=address.filter(|&q|
            v.key.projection.len()==1 && !t.temporaries.hidden(&t.vars[q])) {
            e.event(t,Event::Change {what:name(t,target),noun:noun(v),through:Some(base.name.clone())});
        } else {received(t,e);}
    } else {received(t,e);}
}

fn destruction(t:&Table,id:usize,c:&Cleanup,answer:Outcome,joint:Option<ScopeDrop>) -> Entry {
    let s=c.subject().0;
    let d=&t.destruction[&c.at];
    let mut e=Entry::new(Key::Cleanup(id),c.at,s);
    let v=&t.vars[s];
    let frequency=match answer {
        Outcome::Whole(rate)=>rate,
        Outcome::InParts(None) if d.replaced=>return e,
        Outcome::InParts(_)=> {
            if joint.is_some() {e.includes.push(Key::Member(id));}
            e.event(t,Event::Leaves {part:None,what:t.scope_name(s).unwrap(),noun:noun(v),
                then:joint.unwrap_or(ScopeDrop::None)});
            return e
        }
    };
    let event=if d.replaced {
        let Some(frequency)=frequency else {return e};
        let value=c.contents_of(s).map_or(v,|p|&t.vars[p.slot]);
        Event::Destruction(Disposal::Old {of:name(t,s),noun:noun(value),frequency})
    } else {
        let then=match frequency {
            Some(Rate::Always)=>ScopeDrop::Dropped {noun:noun(v).into()},
            Some(Rate::Conditional(f))=>ScopeDrop::IfPresent(f),
            None=>{
                let (value,lost)=c.contents_of(s).map_or((s,&c.lost),|v|(v.slot,&v.moved));
                if lost.is_empty() {return e}
                let lines=NonEmpty::collect(rows(t,lost)).unwrap();
                if lost.iter().all(|m|t.consumes(value,m)) {ScopeDrop::Moved {lines}}
                else {ScopeDrop::Partial {lines}}
            }
        };
        Event::Leaves {part:None,what:t.scope_name(s).unwrap(),noun:noun(v),then}
    };
    e.event(t,event);
    e
}

fn access(t:&Table,i:Input) -> Entry {
    let n=i.at;
    let step=&t.steps[n];
    let u=t.operand(i);
    let s=u.slot;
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
                e.event(t,Event::Leaves {part:None,what,noun:noun(&t.vars[s]),then:ScopeDrop::None});
            }
        }
        Operation::Store => store(t,n,s,&mut e),
        Operation::Drop => e.includes.push(Key::Drop(n)),
        Operation::Move if step.form==Form::Return && s==0 => {}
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
    if !b.tracked || matches!(t.limits.calls.get(&b.id),Some(CallLimit::Within{..})) {return e;}
    let edge=r.edge.filter(|_|!r.certain);
    let site=match edge {
        None=>e.site(t),
        Some(_) if t.limits.ends[i].missing_on.is_some()=>Evidence {way:edge,..e.site(t)},
        Some(w)=>{
            let mut site=crossing(t,e.fact,w);
            site.entering|=t.made_again(b.id,site.at);
            site
        }
    };
    let at=site.at;
    let loan=t.ending_loan(r).unwrap();
    let ending=match t.limits.ends[i].last.as_slice() {
        [from] if *from!=s && !t.limits.ends[i].checked_only => Event::Transfer(Passage::Back {
            from:Located::new(Tip::Column(*from,at),None),to:Located::new(Tip::Column(s,at),loan),
        }),
        _=>Event::End {cause:None,loan},
    };
    e.facts.push(event(t,site,ending));
    e
}

pub(super) fn collect(t:&Table) -> Result<Ledger<Complete>,UnprovedDrop> {
    let mut entries=vec![];
    let mut arguments=BTreeSet::new();
    for (s,v) in t.vars.iter().enumerate() {
        if v.parent.is_none() && v.storage==Storage::Argument || v.captured==Some(s) ||
            v.incoming_static() && v.static_item() && v.written.is_none() {
            let mut e=Entry::new(Key::Entry(s),0,s);
            let mut site=e.site(t);
            site.row=t.source.first;
            if v.storage==Storage::Argument {
                arguments.insert(s);
                for &part in t.routes.fields(s) {
                    let mut a=Entry::new(Key::Entry(part),0,part);
                    let mut origin=a.site(t);
                    origin.row=t.source.first;
                    a.facts.push(event(t,origin,Event::Store(Receipt::Into {
                        what:name(t,part),noun:noun(&t.vars[part]),supply:Assignment::Value,
                    })));
                    entries.push(a);
                }
                e.facts.push(event(t,site,Event::Transfer(Passage::Parameter {
                    passing:passing(v),from:Tip::Caller,to:Located::new(Tip::Column(s,0),name(t,s)),noun:noun(v),
                })));
            } else {e.state(site,captured(t,s));}
            entries.push(e);
        }
    }
    for (n,step) in t.steps.iter().enumerate() {
        for index in 0..step.uses.len() {entries.push(access(t,Input {at:n,index}));}
        if step.invocation().is_some() && step.form!=Form::Diverge {
            if let Some(s)=step.dest().filter(|&s|!t.vars[s].ty.unit && !t.vars[s].static_address()) {
                let rs=&t.routes.results[n];
                if rs.len()>1 {
                    for (k,route) in rs.iter().enumerate() {
                        let mut d=Entry::new(Key::Delivery(n,k),n,s);
                        result_transfer(t,n,s,route,&mut d);
                        entries.push(d);
                    }
                }
            }
        }
        if let Some(s)=step.dest().filter(|_|!step.check() && step.form!=Form::Diverge) {
            for &part in t.routes.fields(s) {
                let mut a=Entry::new(Key::Field(n,part),n,part);
                received(t,&mut a);
                entries.push(a);
            }
        }
        if step.form==Form::Return {
            for &s in &arguments {
                if t.routes.uses[s].closes.is_empty() {
                    let Some(what)=t.scope_end(s,At::Before(n)) else {continue};
                    let mut e=Entry::new(Key::Scope(n,s),n,s);
                    e.event(t,Event::Leaves {part:None,what,noun:noun(&t.vars[s]),then:ScopeDrop::None});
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
    // A Copy owner has StorageDead but no Drop. Preserve its real
    // scope event on the columns of its fields. After a Drop this
    // bare scope can meet the explicit outcome just as for the owner.
    let mut scopes=vec![];
    for e in &entries {
        for r in &e.facts {
            let rustviz_words::Fact::Event {what:Event::Leaves {what,..},..}=&r.data else {continue};
            for &s in t.routes.fields(e.slot) {
                let mut f=Entry::new(Key::Scope(e.at,s),e.at,s);
                f.event(t,Event::Leaves {what:what.clone(),part:Some(name(t,s)),
                    noun:noun(&t.vars[s]),then:ScopeDrop::None});
                scopes.push(f);
            }
        }
    }
    entries.extend(scopes);
    let mut assigned=BTreeSet::new();
    for (i,field) in t.field_ends.iter().enumerate() {
        let c=&t.cleanup[field.cleanup];
        let s=field.slot;
        let mut e=Entry::new(Key::FieldEnd(i),c.at,s);
        if let Some(id)=field.member {
            assigned.insert(id);
            e.includes.push(Key::Member(id));
        }
        let term=noun(&t.vars[s]);
        let then=match &field.fate {
            FieldFate::Scope=>ScopeDrop::None,
            FieldFate::Moved(m)=>ScopeDrop::Moved {lines:NonEmpty::collect(rows(t,m)).unwrap()},
            FieldFate::Drop(Rate::Always)=>ScopeDrop::Dropped {noun:term.clone().into()},
            FieldFate::Drop(Rate::Conditional(f))=>ScopeDrop::IfPresent(*f),
        };
        e.event(t,Event::Leaves {what:t.scope_name(c.subject().0).unwrap(),part:Some(name(t,s)),
            noun:term,then});
        entries.push(e);
    }
    let mut shared=t.common_fate(&members);
    for (id,c) in t.cleanup.iter().enumerate() {
        let joint=shared.remove(&id).filter(|_|!assigned.contains(&id));
        let covered=joint.is_some() || assigned.contains(&id);
        let outcome=c.outcome?;
        let mut cleanup=destruction(t,id,c,outcome,joint);
        let drop=&t.destruction[&c.at];
        // A replacement can also drop a field never mentioned
        // in the source. Keep that event with the written store.
        if drop.replaced && t.vars[cleanup.slot].named_field() && !members.contains(&cleanup.slot) {
            cleanup.slot=drop.place;
        }
        entries.push(cleanup);
        if covered {continue;}
        if let Outcome::InParts(Some(frequency))=outcome {
            let s=c.member_value().0;
            let column=if members.contains(&s) || t.vars[s].captured==Some(s) {s} else {c.subject().0};
            let mut e=Entry::new(Key::Member(id),c.at,column);
            let ty=if column==s {noun(&t.vars[s])} else {t.vars[s].ty.spelling.clone()};
            let named=column!=s && t.vars[s].named_field();
            e.event(t,Event::Destruction(Disposal::Part {of:name(t,s),noun:ty,frequency,named}));
            entries.push(e);
        }
    }
    for (i,d) in t.detached.iter().enumerate() {
        for (k,u) in d.step.uses.iter().enumerate() {entries.push(Entry::new(Key::OffGraph(i,k),0,u.slot));}
    }
    for b in &t.borrows {
        let mut e=Entry::new(Key::Issue(b.id),t.graph.id(b.made).unwrap_or(0),b.place);
        if let Some(s)=t.guard_binding(b.id) {
            e.slot=s;
            e.state(e.site(t),guard(t,s));
        } else if let Some(input)=t.expansions.reads.get(&b.id) {
            e.at=input.at;
            e.event(t,Event::Inspect{ what:name(t,b.place),discriminant:false });
        }
        entries.push(e);
    }
    for (i,r) in t.relations.ends.iter().enumerate() {entries.push(end(t,i,r));}
    for (i,f) in t.saved.iter().enumerate() {
        entries.push(Entry::new(Key::Saved(i), f.at.unwrap_or(0),f.place.unwrap_or(0)));
    }
    Ok(Ledger::new(entries))
}
