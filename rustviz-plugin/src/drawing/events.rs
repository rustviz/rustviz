//! Turn a checked operand or an edge transition into the marks that
//! explain it. Source and destination come from the same operand route.
use super::{explain::*, ledger::*};
use crate::checker::*;
use rustviz_words::{By,Claim,How,Keeper,Then,To};
use std::collections::BTreeSet;

fn destination(t:&Table, r:&Route) -> (To,Option<Tip>) {
    let n = r.via.last().unwrap().at;
    match r.to {
        Sink::Value(s) => (To::New { noun:t.vars[s].ty.noun.clone() },None),
        Sink::Caller => (To::Place("the caller".into()),Some(Tip::Caller)),
        Sink::Call(f) => (To::Into(call_name(t,f)),Some(Tip::Call(f))),
        Sink::Place(s) => (To::Place(name(t,s)),Some(Tip::Column(s,n))),
        Sink::Component { at,of } => {
            let tip = match t.routes.result[at] {
                Some(Sink::Caller) => Some(Tip::Caller),
                Some(Sink::Place(s)) => Some(Tip::Column(s,t.routes.destination[at].unwrap())),
                Some(Sink::Call(n)) => Some(Tip::Call(n)),
                _ => None,
            };
            let to = if t.steps[at].closure.is_some() { To::Into("the closure".into()) }
                else { To::New { noun:t.vars[of].ty.noun.clone() } };
            (to,tip)
        }
        Sink::Read => (To::Into("this line".into()),None),
    }
}

fn borrow(t:&Table,b:&Borrow,r:&Route) -> Claim {
    if b.guard.is_some() { return Claim::Guard { what:name(t,b.place) }; }
    let loan = b.words(name(t,b.place)).unwrap();
    let mut then = Then::Made;
    let by = match r.to {
        Sink::Call(n) if t.source.sites[n].generated==Written::For => By::ForLoop,
        Sink::Call(n) => {
            let by = By::Call(call_name(t,n));
            if t.limits.read_during.contains(&b.id) && b.two_phase && b.activation.is_some() && t.vars[b.place].behind_ref.is_none() && t.vars[b.place].ty.regions.is_empty() {
                return Claim::Reserved { by,loan };
            }
            if t.limits.contained.get(&b.id)==Some(&n) { then = Then::OnlyHere; }
            else if let Some(Sink::Place(s)) = t.routes.result[n] {
                if !t.vars[s].temporary() { then = Then::For(vec![Keeper(name(t,s))]); }
            }
            by
        }
        Sink::Place(s) if !t.vars[s].temporary() => By::Holder(Keeper(name(t,s))),
        Sink::Component { at,of } if t.steps[at].closure.is_some() => {
            if t.vars[of].temporary() { By::ThisLine } else { By::Closure(name(t,of)) }
        }
        Sink::Component { of,.. } if of!=0 && !t.vars[of].temporary() => By::Holder(Keeper(name(t,of))),
        _ => By::ThisLine,
    };
    Claim::BorrowMade { by,loan,then,reborrow:t.vars[b.place].behind_ref.is_some() }
}

fn transfer(t:&Table,i:Input,e:&mut Entry) {
    let n = i.at;
    let operand = t.operand(i);
    let s = operand.slot;
    let step = &t.steps[n];
    let r = &t.routes.paths[&i];
    let (to,tip) = destination(t,r);
    let what = name(t,s);
    let (tag,event,kind) = match operand.op {
        Operation::Borrow => {
            let id = step.loan.expect("MIR Ref without its origin");
            let b = &t.borrows[id];
            ("lend",borrow(t,b,r),Some(What::Lend { mutable:b.how==Some(How::Mutable) }))
        }
        Operation::Address => {
            let p = match r.to { Sink::Place(p) => p, _ => step.dest().unwrap_or(s) };
            ("raw",Claim::RawPointer { what:name(t,p),to:what },None)
        }
        _ if step.loan.is_some_and(|b| t.borrows[b].guard.is_some()) =>
            ("guard",Claim::Guard { what },None),
        _ if r.to==Sink::Read || matches!(operand.op,Operation::Inspect|Operation::Read) =>
            ("test",Claim::Reads { what,discriminant:step.form==Form::Test },None),
        Operation::Copy => {
            let copied = match to {
                To::Place(to) => Claim::CopiedTo { what,to,into:false },
                To::Into(f) => Claim::CopiedTo { what,to:f.into(),into:true },
                To::New { noun } => Claim::CopiedIntoNew { what,noun },
            };
            ("copy",copied,Some(What::Copy))
        }
        Operation::Move => ("move",Claim::Moves { what,to },Some(What::Move)),
        _ => unreachable!(),
    };
    let mut why = e.reason(t).with(t,event);
    if let (Some(what),Some(to)) = (kind,tip) {
        e.link = Some(Link { from:Tip::Column(s,n),to,what,why:why.clone(),via:r.via.clone() });
    }
    if let Some(id)=step.loan.filter(|_|operand.op==Operation::Borrow) {
        // A later drop that may read the loan explains its duration
        // at the event. A line states just the restriction.
        let ends=t.limits.future[n].get(&id);
        if let Some(&i)=ends.and_then(|es|es.first().filter(|_|es.len()==1)) {
            let reason=&t.limits.ends[i];
            if reason.by_drop && t.relations.ends[i].certain {
                if let [holder]=reason.last[..] {
                    let line=t.source.sites[t.relations.ends[i].at].row;
                    why.say(t,Claim::UntilDrop { loan:t.borrows[id].words(name(t,s)).unwrap(),
                        holder:Keeper(name(t,holder)),line });
                }
            }
        }
    }
    e.pin(s,tag,why);
}

fn store(t:&Table,n:Point,s:Slot,e:&mut Entry) {
    let v = &t.vars[s];
    let step = &t.steps[n];
    if step.form==Form::Diverge { return; }
    let init = t.flow.value(&t.graph,s,At::Before(n));
    let mut why = e.reason(t);
    let tag;
    if v.storage==Storage::Return && v.parent.is_none() {
        if v.ty.unit { return; }
        why.say(t,Claim::CallerGetsThis { noun:noun(v) });
        tag="init";
    } else if v.behind_ref.is_some() {
        let base = &t.vars[v.root()];
        let address = t.reaching.get(&t.graph,At::Before(n)).target(&base.key);
        if let Some(target) = address.filter(|_| v.key.projection.len()==1) {
            why.say(t,Claim::ChangesThrough { what:name(t,target),through:base.name.clone() });
        } else { why.say(t,Claim::Changes { what:name(t,s) }); }
        tag="change";
    } else if init.whole() && v.ty.copy && v.ty.reference.is_none() {
        why.say(t,Claim::Changes { what:name(t,s) });
        tag="change";
    } else {
        let get = match &step.call {
            Some(_) if v.temporary() => Claim::ResultIsTemporary { of:call_name(t,n),noun:noun(v) },
            _ => Claim::GetsNew { what:name(t,s),noun:noun(v) },
        };
        why.say(t,get);
        tag="init";
    }
    e.pin(s,tag,why);
}

fn destruction(t:&Table,n:Point,d:&Destruction,e:&mut Entry) {
    e.includes.push(Fact::Drop(n));
    let s = d.place;
    let v = &t.vars[s];
    let how = d.frequency;
    if d.replaced {
        if how!=Frequency::Never {
            e.dot(t,if how==Frequency::Always { "old" } else { "old-if" },
                  Claim::OldDropped { of:name(t,s),conditional:how==Frequency::Sometimes });
        }
        return;
    }
    match how {
        Frequency::Always => {
            let part = d.parts.first().copied().filter(|_| d.parts.len()==1).unwrap_or(s);
            let noun = if d.destructor && v.ty.is_box && d.parts.is_empty() {
                "allocation".into()
            } else { noun(&t.vars[part]) };
            e.dot(t,"drop",Claim::ItsDropped { noun });
        }
        Frequency::Sometimes => e.dot(t,"drop-if",Claim::DroppedIfThere),
        Frequency::Never => {
            let before = t.state(s,At::Before(n));
            if !before.lost.is_empty() && !before.value.present {
                e.dot(t,"never",Claim::ItMovedOut { lines:rows(t,&before.lost) });
            }
        }
    }
}

fn access(t:&Table,i:Input) -> Entry {
    let n = i.at;
    let step = &t.steps[n];
    let u = t.operand(i);
    let s = u.slot;
    let v = &t.vars[s];
    let mut e = Entry::new(Fact::Access(i),n,s);
    if step.check() { return e; }
    match u.op {
        Operation::Begin => {
            if t.source.bindings.get(&s).is_some_and(|b| b.uninitialized) {
                e.dot(t,"declare",Claim::NoValue { what:name(t,s),may:false });
            }
        }
        Operation::Close if t.flow.value(&t.graph,s,At::Before(n)).stored =>
            e.dot(t,"scope",Claim::OutOfScope { what:name(t,s) }),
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
    let b = &t.borrows[r.loan];
    let s = b.place;
    let n = r.at;
    let mut e = Entry::new(Fact::End(i),n,s);
    if b.source!=Source::Reference || b.guard.is_some() || b.made==t.graph.at(n) { return e; }
    // An untracked Ref has a lifetime, but there is no restriction
    // on the source binding to give back.
    if !b.tracked || t.limits.contained.contains_key(&b.id) { return e; }
    let reason = &t.limits.ends[i];
    let last = match reason.last.as_slice() {
        [l] if reason.unused_after && !reason.by_drop && !t.vars[*l].temporary() => Some(Keeper(name(t,*l))),
        _ => None,
    };
    let at = r.edge.filter(|_| !r.certain).map_or(n,|w| t.graph.edges[w].to);
    let why = Reason::new(t,e.fact,at,r.edge.filter(|_| !r.certain)).with(t,Claim::BorrowEnds {
        last,loans:b.words(name(t,s)).unwrap().into(),branch:!r.certain,
    });
    if let [from] = &reason.last[..] {
        if *from!=s && !t.vars[*from].temporary() {
            e.link = Some(Link { from:Tip::Column(*from,at), to:Tip::Column(s,at),
                what:What::Back { mutable:b.how==Some(How::Mutable) },why:why.clone(),via:vec![] });
            e.pin(*from,"gives",why.clone());
        }
    }
    e.pin(s,"back",why);
    e
}

pub(super) fn collect(t:&Table) -> Ledger {
    let mut entries = vec![];
    let mut arguments = BTreeSet::new();
    for (s,v) in t.vars.iter().enumerate() {
        if v.parent.is_none() && matches!(v.storage,Storage::Argument|Storage::Static|Storage::Capture) || v.captured==Some(s) {
            let mut e = Entry::new(Fact::Entry(s),0,s);
            let mut why = e.reason(t);
            why.row = t.source.first;
            let claim = if v.storage==Storage::Argument {
                arguments.insert(s);
                Claim::Passed { noun:noun(v),to:name(t,s) }
            } else { Claim::Holds { what:name(t,s),owns:false,noun:noun(v) } };
            why.say(t,claim);
            e.pin(s,"param",why);
            entries.push(e);
        }
    }
    for (n,step) in t.steps.iter().enumerate() {
        for index in 0..step.uses.len() { entries.push(access(t,Input { at:n,index })); }
        if step.form==Form::Return {
            for &s in &arguments {
                if t.routes.uses[s].closes.is_empty() {
                    let mut e = Entry::new(Fact::Scope(n,s),n,s);
                    e.dot(t,"scope",Claim::OutOfScope { what:name(t,s) });
                    entries.push(e);
                }
            }
        }
    }
    for (i,d) in t.detached.iter().enumerate() {
        for (k,u) in d.step.uses.iter().enumerate() { entries.push(Entry::new(Fact::OffGraph(i,k),0,u.slot)); }
    }
    for b in &t.borrows {
        entries.push(Entry::new(Fact::Issue(b.id),t.graph.id(b.made).unwrap_or(0),b.place));
    }
    for (i,r) in t.relations.ends.iter().enumerate() { entries.push(end(t,i,r)); }
    for (i,f) in t.saved.iter().enumerate() {
        entries.push(Entry::new(Fact::Saved(i), f.at.unwrap_or(0),f.place.unwrap_or(0)));
    }
    Ledger { entries }
}
