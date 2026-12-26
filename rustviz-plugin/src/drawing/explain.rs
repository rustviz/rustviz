//! Select typed reasons for a particular edge of a column. No access to
//! the page, to other marks, or to the text made from these reasons.
use crate::checker::*;
use rustviz_words::{TypeName,TypeForm,Rule,State as Status,NonEmpty,Declaration,How,Keeper,Name,Part};
use std::collections::BTreeSet;

pub(super) fn noun(v: &Variable) -> TypeName {
    if v.temporary() {return v.ty.spelling.clone()}
    v.ty.noun.clone().unwrap_or_else(||TypeName::of(TypeForm::Value))
}

pub(super) fn name(t:&Table,s:Slot) -> Name { t.vars[s].name.clone() }
pub(super) fn point_to(v:&Variable) -> Name {
    v.name.pointed_to()
}

/// How a place itself behaves when assigned or passed — mutually exclusive
/// by construction so a header can never claim a move and forbid it at once.
enum Transfer {
    Copy(TypeName),
    Move(TypeName),
    MutableRef,
    Blocked(Rule),
    None,
}

fn blocking_rule(t:&Table,s:Slot) -> Option<Rule> {
    let v = &t.vars[s];
    let what = &v.name;
    if let Some(receiver) = t.source.receivers.get(&s) {
        return Some(Rule::Declaration {
            what: receiver.clone(),
            rule: Declaration::BehindReference { target: what.clone() },
        });
    }
    let mut chain = vec![s];
    while let Some(p) = t.vars[*chain.last().unwrap()].parent {
        chain.push(p);
    }
    chain.reverse();
    if v.behind_ref.is_some() {
        for w in chain.windows(2) {
            let (base, child) = (w[0], w[1]);
            let b = &t.vars[base];
            if t.vars[child].key.projection.last() == Some(&Part::Deref)
                && !b.static_address()
                && b.ty.reference.is_some()
            {
                if b.storage == Storage::Capture && b.captured.is_none() {
                    continue;
                }
                return Some(Rule::Declaration {
                    what: name(t, base),
                    rule: Declaration::BehindReference { target: what.clone() },
                });
            }
        }
        if v.behind_source_ref {
            return Some(Rule::Declaration {
                what: t.environment.name(),
                rule: Declaration::BehindReference { target: what.clone() },
            });
        }
    }
    for w in chain.windows(2) {
        let (base, child) = (w[0], w[1]);
        let b = &t.vars[base];
        if matches!(t.vars[child].key.projection.last(), Some(Part::Field(_)))
            && b.ty.has_destructor
            && !b.ty.is_box
        {
            return Some(Rule::Declaration {
                what: name(t, base),
                rule: Declaration::HasDrop { noun: noun(b) },
            });
        }
    }
    None
}

pub(super) fn header(t:&Table,s:Slot) -> Vec<Rule> {
    let v = &t.vars[s];
    let what = &v.name;
    let binding = v.binding;
    let transfer = if !v.ty.copy && !v.can_move_out {
        blocking_rule(t, s).map_or(Transfer::None, Transfer::Blocked)
    } else if v.temporary() || v.storage==Storage::Indirect ||
        v.storage==Storage::Static && !(v.in_static() && v.ty.copy) {
        Transfer::None
    } else if v.ty.reference==Some(How::Mutable) {
        Transfer::MutableRef
    } else if let Some(ty)=&v.ty.assignment_type {
        if v.ty.copy { Transfer::Copy(ty.clone()) } else { Transfer::Move(ty.clone()) }
    } else {
        Transfer::None
    };
    let mut rules = Vec::new();
    match &transfer {
        Transfer::Copy(ty) => rules.push(Rule::Assigning {what:what.clone(),noun:ty.clone(),copies:true,binding}),
        Transfer::Move(ty) => rules.push(Rule::Assigning {what:what.clone(),noun:ty.clone(),copies:false,binding}),
        Transfer::MutableRef => rules.push(Rule::PassingMutable {what:what.clone(),binding}),
        Transfer::Blocked(_)|Transfer::None => {}
    }
    if v.binding == Some(rustviz_words::Binding::Fixed) {
        rules.push(Rule::Immutable { what:what.clone() });
    }
    if let Transfer::Blocked(rule) = transfer {
        rules.push(rule);
    }
    let mut add = |rule| rules.push(Rule::Declaration { what:what.clone(),rule });
    if v.in_static() {
        let item=&t.vars[super::plan::family(t,s)];
        if item.writable {
            if !v.ty.copy {add(Declaration::StaticMove);}
        } else if v.static_item() {
            add(Declaration::Static {copies:v.ty.copy});
        } else {
            add(Declaration::StaticField {item:item.name.clone(),copies:v.ty.copy});
        }
    }
    match v.ty.reference {
        Some(How::Shared) => add(Declaration::ImmutableReference {
            target:point_to(v), pointee_copy:v.ty.pointee_copy,
        }),
        Some(How::Mutable) if !v.ty.pointee_copy =>
            add(Declaration::BehindReference { target:point_to(v) }),
        _ => {}
    }
    if let Some(depths)=t.routes.borrowed_derefs.get(&s) {
        if depths.contains(&1) {
            add(Declaration::ThroughDeref { depth:1,further:vec![] });
        }
        // A direct and a transitive target have separate names. Keep
        // every compiler depth covered by the transitive declaration.
        let mut chain=depths.range(2..).copied();
        if let Some(depth)=chain.next() {
            add(Declaration::ThroughDeref { depth,further:chain.collect() });
        }
    }
    if v.ty.indexed_noncopy || t.routes.indexed.contains(&s) { add(Declaration::ThroughIndex { index:"i".into() }); }
    if v.ty.nameable_parts && v.ty.has_destructor && !v.ty.is_box { add(Declaration::HasDrop { noun:noun(v) }); }
    rules
}

pub(crate) fn call_name(t:&Table,n:Point) -> rustviz_words::Callee {
    t.steps[n].invocation().expect("call endpoint").name.clone()
}

/// What a loan is held by when all the live local names belong to
/// intermediary storage. These are the destinations of the same loan.
fn carried(t:&Table,l:&Borrow) -> Name {
    if let Some(bound)=t.vars[l.into].guard_of { return name(t,bound.index()); }
    if !t.vars[l.into].temporary() && l.into!=0 { return name(t,l.into); }
    let Some(at) = t.graph.id(l.made) else { return name(t,l.into) };
    match t.routes.result(at) {
        Some(Sink::Call(n)) => call_name(t,n).into(),
        Some(Sink::Caller) => Name::caller(),
        Some(Sink::Place(s)) | Some(Sink::Component { of:s,.. }) => name(t,s),
        _ => name(t,l.into),
    }
}

/// Use the same name for a keeper in a live restriction and in
/// its ending. Even an implicit iterator keeps its MIR identity.
pub(super) fn keeper(t:&Table,s:Slot) -> Keeper {
    let v=&t.vars[s];
    let mut what=name(t,s);
    if v.storage==Storage::Return {what.text=Name::caller().text;}
    else if v.temporary() && v.generated==Written::For {what.text=Name::loop_name(None,1).text;}
    Keeper(what)
}

fn keepers(t:&Table,limits:&[&Limit]) -> Vec<Keeper> {
    let mut names = Vec::new();
    let mut keys = BTreeSet::new();
    for &s in limits.iter().flat_map(|l| &l.by) {
        let v=&t.vars[s];
        keys.insert((v.storage==Storage::Return, v.temporary() && v.generated==Written::For, s));
    }
    // With nested iteration both implicit iterators can hold the
    // same loan. Distinguish their source locations within the list.
    let several=keys.iter().filter(|(_,is_loop,_)|*is_loop).nth(1).is_some();
    let mut occurrences=std::collections::BTreeMap::new();
    for (_,is_loop,s) in keys {
        let holder=if several && is_loop {
            let row=t.printed(t.vars[s].row);
            let n=occurrences.entry(row).or_insert(0);
            *n+=1;
            Keeper(Name {text:Name::loop_name(row,*n).text,..name(t,s)})
        } else {keeper(t,s)};
        names.push(holder);
    }
    if names.is_empty() {
        for l in limits {
            let x = Keeper(carried(t,&t.borrows[l.loan]));
            if !names.contains(&x) { names.push(x); }
        }
    }
    names
}

fn shared(t:&Table,s:Slot,access:&SharedAccess) -> Status {
    use rustviz_words::Certainty;
    let (by,may)=match access {
        SharedAccess::Environment(also)=>{
            let closure=std::iter::once(Keeper(t.environment.name()));
            (NonEmpty::collect(closure.chain(also.iter().map(|&h|keeper(t,h)))).unwrap(),Certainty::Certain)
        }
        SharedAccess::LentTo(slots)=>(NonEmpty::collect(slots.as_slice().iter().map(|&h|keeper(t,h))).unwrap(),Certainty::Certain),
        SharedAccess::Possible{by,choice}=>(NonEmpty::one(keeper(t,*by)),Certainty::Possible(*choice)),
    };
    let loan=rustviz_words::Loan::record(name(t,s),How::Shared,None);
    Status::Lent(rustviz_words::Lending {loan,by,may,line:None,indirect:false})
}

pub(super) fn captured(t:&Table,s:Slot) -> Status {
    match t.state(s,At::Before(0)).shared {
        Some(a)=>shared(t,s,&a),
        None=>held(t,s),
    }
}

pub(super) fn held(t:&Table,s:Slot) -> Status {
    let v=&t.vars[s];
    Status::Held { what:name(t,s),owns:v.ty.needs_drop,noun:noun(v) }
}

fn target(t:&Table,s:Slot,st:&State) -> Option<Status> {
    let how=t.vars[s].ty.reference?;
    let dst=st.target.one().filter(|&p|!t.vars[p].temporary())?;
    Some(Status::Reference {what:name(t,s),how,to:name(t,dst)})
}

pub(super) fn reference(t:&Table,s:Slot,at:At,row:&impl Fn(&Taken)->usize) -> Status {
    let st=t.state(s,at);
    if !st.value.whole() {return unavailable(t,s,&st,false,at,row);}
    resource(t,s,&st,at)
}

fn resource(t:&Table,s:Slot,state:&State,at:At) -> Status {
    let v = &t.vars[s];
    if let Some(status)=target(t,s,state) {return status;}
    if let Some(borrows)=NonEmpty::collect(t.lenders(s,at,state)) {
        return Status::Carrier {what:Keeper(name(t,s)),owns:v.ty.needs_drop,noun:noun(v),borrows};
    }
    held(t,s)
}

pub(super) fn rows(t:&Table,lost:&[Taken]) -> Vec<rustviz_words::Row> {
    lost.iter().map(|m|t.printed(m.row).unwrap()).collect::<BTreeSet<_>>().into_iter().collect()
}

fn unavailable(t:&Table,s:Slot,state:&State,until_new:bool,position:At,row:&impl Fn(&Taken)->usize) -> Status {
    let value=state.value;
    let Some(moved)=t.movement(s,position,&state.lost,row) else {
        let may=if value.present {
            rustviz_words::Certainty::Possible(t.value_choice(s,&[position]).unwrap())
        } else {rustviz_words::Certainty::Certain};
        return Status::Empty {what:name(t,s),may};
    };
    let may=if moved.possible {
        rustviz_words::Certainty::Possible(t.move_choice(s,&[position],&state.lost).unwrap())
    } else {rustviz_words::Certainty::Certain};
    let mut groups=moved.by_lines.into_iter().map(|(rows,parts)|rustviz_words::MovedParts {
        what:NonEmpty::collect(parts.into_iter().map(|p|name(t,p))).unwrap(),
        lines:NonEmpty::collect(rows.into_iter().map(|r|t.printed(r).unwrap())).unwrap(),
    });
    Status::Moved {first:groups.next().unwrap(),also:groups.collect(),may,
        whole:moved.partial.then(||name(t,s)),until_new:until_new && !moved.partial}
}

pub(super) fn guard(t:&Table,s:Slot)->Status {
    Status::Guard {what:name(t,s),read_only:!t.vars[s].ty.copy}
}

pub(super) fn edge(t:&Table,s:Slot,place:At,line:Option<rustviz_words::Deadline>,interval:&Interval,row:&impl Fn(&Taken)->usize) -> Status {
    let state=&interval.state;
    if state.guard.is_some() {return guard(t,s);}
    if !state.value.whole() {return unavailable(t,s,state,interval.until_new,place,row);}
    let group:Vec<_>=interval.group(t).collect();
    if let Some(first)=group.first() {
        let borrow=&t.borrows[first.loan];
        let lo=|| t.restriction_on(first.loan,s).unwrap();
        if group.iter().all(|l| t.internal_guard(l.loan)) {
            return Status::Guard { what:name(t,s),read_only:false };
        }
        match first.mode {
            Mode::Fixed => return Status::Guard { what:name(t,s),read_only:false },
            Mode::Reserved => {
                if let Some(n)=borrow.activation.and_then(|l|t.graph.id(l)) {
                    if t.steps[n].invocation().is_some() {
                        return Status::Reserved { by:rustviz_words::By::Call(call_name(t,n)),loan:lo() };
                    }
                }
            }
            Mode::Shared | Mode::Exclusive if first.mode==Mode::Exclusive || state.readable => {
                let by=NonEmpty::collect(keepers(t,&group)).expect("a loan has an origin");
                let may=if interval.may {
                    let f=group.iter().find_map(|l|t.loan_choice(place,l.loan)).unwrap();
                    rustviz_words::Certainty::Possible(f)
                } else {rustviz_words::Certainty::Certain};
                let indirect=group.iter().any(|l|l.indirect);
                return Status::Lent(rustviz_words::Lending { loan:lo(), by, may, line, indirect });
            }
            _=>{}
        }
    }
    if state.readable {
        if let Some(access)=&state.shared {return shared(t,s,access)}
    }
    resource(t,s,state,place)
}
