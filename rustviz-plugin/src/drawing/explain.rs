//! Select typed reasons for a particular edge of a column. No access to
//! the page, to other marks, or to the text made from these reasons.
use crate::checker::*;
use rustviz_words::{Rule,State as Status,NonEmpty,Declaration,How,Keeper,Loan,Name};
use std::collections::BTreeSet;

pub(super) fn noun(v: &Variable) -> String {
    v.ty.noun.clone().unwrap_or_else(||"value".into())
}

pub(super) fn name(t:&Table,s:Slot) -> Name { t.vars[s].name.clone() }
pub(super) fn point_to(v:&Variable) -> Name {
    let mut what = v.name.clone();
    what.text = format!("what {} points to",v.label);
    what
}

pub(super) fn header(t:&Table,s:Slot) -> Vec<Rule> {
    let v = &t.vars[s];
    let what = &v.name;
    let mut rules = Vec::new();
    if !v.temporary() && v.storage!=Storage::Static {
        use rustviz_words::Binding;
        let binding = v.parent.is_none().then_some(if v.writable {
            Binding::Mutable {used:v.requires_mut}
        } else {Binding::Fixed});
        if v.ty.reference==Some(How::Mutable) {
            rules.push(Rule::PassingMutable {what:what.clone(),binding});
        } else if let Some(ty)=&v.ty.assignment_type {
            rules.push(Rule::Assigning {what:what.clone(),noun:ty.clone(),copies:v.ty.copy,binding});
        }
    }
    if v.ty.reference.is_none() && !v.writable && !v.temporary() && v.parent.is_none() && v.storage!=Storage::Static {
        rules.push(Rule::Immutable { what:what.clone() });
    }
    let mut add = |rule| rules.push(Rule::Declaration { what:what.clone(),rule });
    if v.ty.reference==Some(How::Shared) && v.ty.pointee_freeze {
        add(Declaration::ImmutableReference { target:point_to(v) });
    }
    else if v.ty.reference.is_some() && !v.ty.pointee_copy {
        add(Declaration::BehindReference { target:point_to(v) });
    }
    if v.ty.indexed_noncopy { add(Declaration::ThroughIndex { index:"i".into() }); }
    if v.ty.nameable_parts && v.ty.has_destructor && !v.ty.is_box { add(Declaration::HasDrop { noun:noun(v) }); }
    rules
}

pub(crate) fn call_name(t:&Table,n:Point) -> String {
    let call = t.steps[n].call.as_ref().expect("call endpoint");
    if t.source.sites[n].generated==Written::For { return "the loop".into(); }
    if call.macro_def.is_some() { return call.written.clone(); }
    call.name.clone()
}

/// What a loan is held by when all the live local names belong to
/// intermediary storage. These are the destinations of the same loan.
fn carried(t:&Table,l:&Borrow) -> Name {
    if !t.vars[l.into].temporary() && l.into!=0 { return name(t,l.into); }
    let Some(at) = t.graph.id(l.made) else { return name(t,l.into) };
    match t.routes.result[at] {
        Some(Sink::Call(n)) => call_name(t,n).into(),
        Some(Sink::Caller) => "the caller".into(),
        Some(Sink::Place(s)) | Some(Sink::Component { of:s,.. }) => name(t,s),
        _ => name(t,l.into),
    }
}

fn keepers(t:&Table,n:Point,limits:&[&Limit]) -> Vec<Keeper> {
    let mut names = Vec::new();
    let mut push = |x:Name| {
        if !names.iter().any(|k:&Keeper| k.0.text == x.text) { names.push(Keeper(x)); }
    };
    let mut keys = BTreeSet::new();
    let mut loop_used = false;
    let mut caller = false;
    for l in limits {
        for &s in &l.by { keys.insert(s); }
        for s in t.relations.holders(n,l.loan) {
            let v = &t.vars[s];
            if v.storage == Storage::Return { caller = true; }
            if v.temporary() && Written::at(v.span)==Written::For { loop_used = true; }
        }
    }
    for s in keys { push(name(t,s)); }
    if loop_used { push("the loop".into()); }
    if caller { push("the caller".into()); }
    if names.is_empty() {
        for l in limits {
            let x = carried(t,&t.borrows[l.loan]);
            if !names.iter().any(|k| k.0.text==x.text) { names.push(Keeper(x)); }
        }
    }
    names
}

fn resource(t:&Table,s:Slot,state:&State,n:Point) -> Status {
    let v = &t.vars[s];
    if let (Some(how),Some(dst)) = (v.ty.reference,state.target.filter(|&s| !t.vars[s].temporary())) {
        return Status::Reference { what:name(t,s),how,to:name(t,dst) };
    }
    let mut borrows: Vec<Loan> = vec![];
    for &id in &state.carries {
        let b = &t.borrows[id];
        if !t.relations.holders(n,id).any(|h| h==v.root()) || b.source != Source::Reference || b.place==s || t.vars[b.place].temporary() { continue; }
        if let Some(loan) = b.words(name(t,b.place)) {
            if !borrows.iter().any(|l| l.what()==loan.what()) { borrows.push(loan); }
        }
    }
    if !borrows.is_empty() && (v.ty.reference.is_none() || borrows.len()==1) {
        return Status::Carrier { what:Keeper(name(t,s)), noun:noun(v),borrows:NonEmpty::collect(borrows).unwrap() };
    }
    Status::Held { what:name(t,s),owns:v.ty.needs_drop,noun:noun(v) }
}

pub(super) fn rows(t:&Table,lost:&[Taken]) -> Vec<usize> {
    lost.iter().map(|m| t.source.sites[m.at].row).collect::<BTreeSet<_>>().into_iter().collect()
}

pub(super) fn edge(t:&Table,s:Slot,place:At,interval:&Interval) -> Status {
    let at=match place {At::Before(n)=>n,At::Along(e)=>t.graph.edges[e].to};
    let state=&interval.state;
    let value=state.value;
    if !value.whole() {
        if state.lost.is_empty() {
            return Status::Empty { what:name(t,s),may:value.present };
        }
        let v=&t.vars[s];
        let parts:BTreeSet<_>=state.lost.iter().map(|m|m.place).collect();
        let partial=parts.iter().all(|&p| p!=s && v.key.contains(&t.vars[p].key));
        let may=if partial {
            parts.iter().any(|&p| t.flow.value(&t.graph,p,place).present)
        } else { value.present };
        let what=if partial { NonEmpty::collect(parts.iter().map(|&p|name(t,p))).unwrap() } else { NonEmpty::one(name(t,s)) };
        return Status::Moved { what,lines:NonEmpty::collect(rows(t,&state.lost)).unwrap(),may,whole:partial.then(||name(t,s)),
            until_new:interval.until_new && !partial };
    }
    let group:Vec<_>=state.limits.iter().filter(|l| Some(l.mode)==interval.mode).collect();
    if let Some(first)=group.first() {
        let borrow=&t.borrows[first.loan];
        let lo=|| borrow.words(name(t,s)).unwrap();
        match first.mode {
            Mode::Fixed => return Status::Guard { what:name(t,s) },
            Mode::Reserved => {
                if let Some(n)=borrow.activation.and_then(|l|t.graph.id(l)) {
                    if t.steps[n].call.is_some() && t.limits.read_during.contains(&first.loan) {
                        return Status::Reserved { by:rustviz_words::By::Call(call_name(t,n)),loan:lo() };
                    }
                }
            }
            Mode::Shared | Mode::Exclusive if first.mode==Mode::Exclusive || state.readable && state.direct_read_known => {
                let by=NonEmpty::collect(keepers(t,at,&group)).expect("a loan has an origin");
                return Status::Lent { loan:lo(), by, may:interval.may, line:interval.until };
            }
            _=>{}
        }
    }
    resource(t,s,state,at)
}
