//! Select typed reasons for a particular edge of a column. No access to
//! the page, to other marks, or to the text made from these reasons.
use crate::checker::*;
use rustviz_words::{Claim,Declaration,How,Keeper,Loan,Name};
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

pub(super) fn header(t:&Table,s:Slot) -> Vec<Claim> {
    let v = &t.vars[s];
    let what = &v.name;
    let mut rules = Vec::new();
    if !v.writable && !v.temporary() && v.parent.is_none() && v.storage!=Storage::Static {
        rules.push(Claim::NotMut { what:what.clone() });
    }
    let mut add = |rule| rules.push(Claim::Declared { what:what.clone(),rule });
    if v.ty.reference==Some(How::Shared) && v.ty.pointee_freeze {
        add(Declaration::ImmutableReference { target:point_to(v) });
    }
    if v.ty.reference.is_some() && !v.ty.pointee_copy {
        add(Declaration::BehindReference { target:point_to(v) });
    }
    if v.ty.indexed_noncopy { add(Declaration::ThroughIndex { index:"i".into() }); }
    if v.ty.has_destructor && !v.ty.is_box { add(Declaration::HasDrop { noun:noun(v) }); }
    rules
}

pub(super) fn call_name(t:&Table,n:Point) -> String {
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

fn resource(t:&Table,s:Slot,state:&State,n:Point) -> Claim {
    let v = &t.vars[s];
    if let (Some(how),Some(dst)) = (v.ty.reference,state.target.filter(|&s| !t.vars[s].temporary())) {
        return Claim::IsReference { what:name(t,s),how,to:name(t,dst) };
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
        return Claim::IsBorrowing { what:Keeper(name(t,s)), noun:noun(v),borrows };
    }
    Claim::Holds { what:name(t,s),owns:!v.ty.copy && v.ty.reference.is_none(),noun:noun(v) }
}

pub(super) fn rows(t:&Table,lost:&[Taken]) -> Vec<usize> {
    lost.iter().map(|m| t.source.sites[m.at].row).collect::<BTreeSet<_>>().into_iter().collect()
}

pub(super) fn edge(t:&Table,s:Slot,e:Way,interval:&Interval) -> Vec<Claim> {
    let at = t.graph.edges[e].to;
    let v = &t.vars[s];
    let state = &interval.state;
    let value = state.value;
    let mut why = Vec::new();
    if !value.whole() {
        if state.lost.is_empty() {
            why.push(Claim::NoValue { what:name(t,s),may:value.present });
            if !v.writable && value.ever && value.present {
                why.push(Claim::Declared { what:name(t,s),rule:Declaration::AlreadyAssigned });
            }
        } else {
            let mut seen = BTreeSet::new();
            for m in &state.lost {
                let part = m.place;
                if !seen.insert(part) { continue; }
                let times:Vec<_> = state.lost.iter().filter(|other| other.place==part).copied().collect();
                let partial = part!=s && v.key.contains(&t.vars[part].key);
                let may = t.flow.value(&t.graph,part,At::Along(e)).present;
                why.push(Claim::MovedOut { what:vec![name(t,if partial { part } else { s })],
                    lines:rows(t,&times),may,whole:partial.then(||name(t,s)),until_new:interval.until_new && !partial });
            }
        }
    }
    let group:Vec<_> = state.limits.iter().filter(|l| Some(l.mode)==interval.mode).collect();
    if let Some(first) = group.first() {
        let borrow = &t.borrows[first.loan];
        let lo = || borrow.words(name(t,s)).unwrap();
        match first.mode {
            Mode::Fixed => why.push(Claim::Guard { what:name(t,s) }),
            Mode::Reserved => {
                if let Some(n) = borrow.activation.and_then(|l| t.graph.id(l)) {
                    if t.steps[n].call.is_some() {
                        why.push(Claim::Reserved { by:rustviz_words::By::Call(call_name(t,n)),loan:lo() });
                    }
                }
            }
            Mode::Shared | Mode::Exclusive if value.whole() && (first.mode==Mode::Exclusive || state.readable && state.direct_read_known) => {
                let by = keepers(t,at,&group);
                if first.for_drop && by.len()==1 {
                    if let Some(line) = interval.until {
                        why.push(Claim::UntilDrop { loan:lo(),holder:by[0].clone(),line });
                    }
                }
                why.push(Claim::Borrowed { loan:lo(), by, may:interval.may, line:interval.until });
            }
            _ => {}
        }
    }
    if why.is_empty() { why.push(resource(t,s,state,at)); }
    why
}
