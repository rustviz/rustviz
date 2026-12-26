//! Compare the two ends of projection. Start with the compiler's operands
//! and successful stores, independently of the appearance table.
//! At the other end, read the actual dots, stretches and arrow ends.
//! All counts are occurrences, including repeated equal-looking operands.
use super::{ledger::*, plan::*};
use crate::checker::*;
use std::collections::{BTreeMap,BTreeSet};

#[derive(Default)]
pub(super) struct Audit {
    pub totals:BTreeMap<String,usize>,
    pub examples:BTreeMap<&'static str,String>,
}
impl Audit {
    fn flag(&mut self, t:&Table, kind:&'static str, detail:impl std::fmt::Debug) {
        *self.totals.entry(format!("structure.{kind}")).or_default()+=1;
        self.examples.entry(kind).or_insert_with(||format!("{} {detail:?}",t.name));
    }

    pub fn body(&mut self,t:&Table,p:&Plan,picture:&Picture) {
        for (&n,d) in &t.destruction {
            if !d.unmapped.is_empty() {self.flag(t,"7.unmapped-drop",(n,&d.unmapped));}
        }
        let mut events = BTreeSet::new();
        let mut transfers = BTreeMap::<Key,Vec<&Arrow>>::new();
        let mut seen_transfers = BTreeSet::new();
        let mut returned = BTreeSet::new();
        let mut expected_returns = BTreeSet::new();
        let mut calls = BTreeSet::new();
        for (c,col) in picture.columns.iter().enumerate() {
            let s=col.slot;
            let v=&t.vars[s];
            let d=&col.drawn;
            for node in &t.graph.nodes {
                if node.before.len()<2 { continue; }
                let mut incoming=node.before.iter().map(|&e|&p.intervals[c][e].state);
                if incoming.clone().any(|i|i.spent()) &&
                    incoming.any(|i|i.readable && !i.carries.is_empty()) {
                    *self.totals.entry("holder.spent.join".into()).or_default()+=1;
                }
            }
            // In display coordinates every stroke touching the same
            // endpoint meets there, even where there is no event.
            let mut seen=BTreeMap::new();
            let mut meet=|node,point| {
                if seen.insert(node,point).is_some_and(|other|other!=point) {
                    self.flag(t,"3.separated-lines",(&v.label,d.rows[&node]));
                }
            };
            let x=|lane:usize|lane as f64*25.;
            let y=|row:usize|row as f64*30.;
            let strokes=super::graph_lines::strokes::strokes(d,&x,&y);
            for a in &strokes {
                let piece=&d.pieces[a.of.0];
                if a.rows.0==d.rows[&piece.from] {meet(piece.from,a.points[0]);}
                if a.rows.1==d.rows[&piece.to] {meet(piece.to,*a.points.last().unwrap());}
            }
            for dot in &d.dots {meet(dot.node,(x(dot.lane),y(dot.row)));}
            let mut occupied=BTreeSet::new();
            for a in &strokes {
                use super::graph_lines::strokes::Brush;
                use rustviz_words::{State,Stretch};
                let line=&col.lines[a.of.0][a.of.1];
                let state=&line.stretch;
                if let Stretch::Here(_)=state {
                    let at=col.lines[a.of.0][a.of.1].point();
                    for r in a.rows.0+1..=a.rows.1 {
                        if !occupied.insert((r,at)) {self.flag(t,"5.repeated-entrance",(s,r,at));}
                    }
                }
                let missing=if let Stretch::Inside{..}=state {
                    // A silent expression has no caption to compare
                    // with. Inspect its compiler state directly.
                    let at=line.point();
                    let raw=t.interval(s,at,&p.intervals[c]);
                    let v=raw.state.value;
                    let missing=!v.stored || !v.present || v.absent && !v.partial;
                    let expected=if missing {Brush::Unusable}
                        else if v.partial {Brush::Part}
                        else if raw.mode()==Some(Mode::Exclusive) {Brush::Lent}
                        else if raw.mode().is_some() || !d.writable {Brush::Hollow}
                        else {Brush::Solid};
                    *self.totals.entry(format!("expression.{expected:?}")).or_default()+=1;
                    if expected!=a.brush || a.waits {
                        self.flag(t,"5.expression-style",(s,a.rows,at,expected,a.brush));
                    }
                    missing
                } else {matches!(state,Stretch::Here(State::Empty{..}|State::Moved{whole:None,..}))};
                let short=a.brush==Brush::Unusable && !a.waits;
                if short!=missing {self.flag(t,"5.style",(&v.label,a.rows,state,a.brush));}
            }
            if d.dots.len()!=col.dots.len() {self.flag(t,"3.orphan-dot",&v.label);}
            for (dot,m) in d.dots.iter().zip(&col.dots) {
                let dup_loans = m.text().duplicate_loan_starts();
                if !dup_loans.is_empty() {
                    self.flag(t,"2.duplicate-loan-start",(&v.label,dot.row,dup_loans));
                }
                if dot.marks.is_empty() || m.causes.is_empty() || m.text().is_empty()
                    || m.causes.iter().any(|r|match (r.fact,&r.data) {
                        (Key::Line(..)|Key::Header(_)|Key::Strand{..},_)=>true,
                        (_,rustviz_words::Fact::Event {..})=>false,
                        // A match guard starts a restriction at a specific
                        // compiler read. It is not a transfer or a line.
                        (Key::Access(i),rustviz_words::Fact::State(rustviz_words::Stretch::Here(
                            rustviz_words::State::Guard {what,read_only:false})))=> {
                            let read=t.operand(i);
                            read.op!=Operation::Inspect || i.at!=r.at ||
                                !t.steps[r.at].loan.is_some_and(|l|t.borrows[l].guard.is_some()) ||
                                t.vars[read.slot].name!=*what
                        }
                        (Key::Issue(loan),rustviz_words::Fact::State(rustviz_words::Stretch::Here(
                            rustviz_words::State::Guard {what,read_only})))=> {
                            t.graph.id(t.borrows[loan].made)!=Some(r.at) ||
                                t.guard_binding(loan)!=Some(s) || *what!=v.name || *read_only==v.ty.copy
                        }
                        (Key::Entry(_),rustviz_words::Fact::State(_))=>false,
                        (Key::Access(_),rustviz_words::Fact::State(rustviz_words::Stretch::Here(
                            rustviz_words::State::Empty {..})))=>false,
                        _=>true,
                    }) {
                    self.flag(t,"3.orphan-dot",(&v.label,dot.row));
                }
                for r in &m.causes {
                    events.insert((s,r.fact));
                    if let Appearance::Transfer(_,What::Back{..},pass)=appearance(r) {
                        // An omitted temporary has no dot at which to
                        // start an arrow. Its lender still has the end.
                        if super::hide::arrow(t,pass).is_none() {
                            expected_returns.insert((r.fact,r.jump));
                        } else {*self.totals.entry("hidden return visits".into()).or_default()+=1;}
                    }
                }
            }
            for (piece,words) in d.pieces.iter().zip(&col.lines) {
                use rustviz_words::{State,Stretch};
                let spans=super::graph_lines::strokes::stretches(d,piece);
                if words.len()!=spans.len() {self.flag(t,"5.missing-state",&v.label);}
                for (m,(a,b)) in words.iter().zip(spans) {
                    let insertion=(a+1..=b).any(|r|t.source.gaps.contains(&r));
                    let length=m.mark().text().len();
                    let mut expected=1;
                    if let Stretch::Here(ref state)=m.stretch {
                        let interval=t.interval(s,m.point(),&p.intervals[c]);
                        let raw=&interval.state;
                        if let State::Moved{first,also,whole,may,..}=state {
                            let settled=|m:&Taken|t.graph.id(m.at)
                                .and_then(|n|picture.moved.get(&(super::plan::owner(t,m.operand),n)).copied()
                                    .or_else(||picture.settled.get(n).copied()))
                                .unwrap_or(m.row);
                            let agrees=t.movement(s,m.point(),&raw.lost,settled).is_some_and(|loss| {
                                expected=loss.by_lines.len();
                                loss.partial==whole.is_some() && loss.possible==may.possible() &&
                                    expected==1+also.len() && std::iter::once(first).chain(also)
                                        .zip(&loss.by_lines).all(|(cause,(rows,parts))|
                                            parts.iter().map(|&p|&t.vars[p].name).eq(cause.what.as_slice()) &&
                                            rows.iter().map(|&r|t.printed(r)).eq(cause.lines.as_slice().iter().copied().map(Some)))
                            });
                            if !agrees {self.flag(t,"5.move-causes",(&v.label,a,b));}
                        }
                        if v.ty.reference.is_some() && interval.tenure!=Tenure::Within {
                            self.flag(t,"4.after-last-use",(&v.label,a,b,m.point()));
                        }
                        let missing=matches!(state,State::Moved{..}|State::Empty{..});
                        if !raw.blocked.is_empty() && (raw.value.whole() || !missing) {
                            self.flag(t,"4.spent-gap",(&v.label,a,b,m.point()));
                        }
                    }
                    match &m.stretch {
                        Stretch::Inside {above,below} => {
                            *self.totals.entry("expression interiors".into()).or_default()+=1;
                            if (*above,*below)!=(a,b) || insertion || length!=0 {
                                self.flag(t,"5.silent-insertion",(&v.label,a,b));
                            }
                        }
                        Stretch::Here(State::Lent(_)|State::Guard{..}|State::Reserved{..}) if !insertion=>
                            self.flag(t,"5.limit-inside-expression",(&v.label,a,b)),
                        Stretch::Here(_) if !insertion=>self.flag(t,"5.state-inside-expression",(&v.label,a,b)),
                        Stretch::Here(_)|Stretch::Elsewhere if length!=expected=>
                            self.flag(t,"5.states",(&v.label,a,b)),
                        _=>{}
                    }
                }
                let a=d.rows[&piece.from];
                let b=d.rows[&piece.to];
                if piece.state==super::graph_lines::lines::State::NOTHING { continue; }
                if a<v.row && v.storage==Storage::Binding {
                    self.flag(t,"4.early",(&v.label,a,v.row));
                }
                for &e in &piece.edges {
                    let Some(_edge)=t.graph.edges.get(e) else { continue };
                    if p.intervals[c][e].tenure==Tenure::Spent {
                        self.flag(t,"4.spent-line",(&v.label,a,b,e));
                    }
                    if v.ty.reference.is_some() && !p.intervals[c][e].needed {
                        self.flag(t,"4.after-last-use",(&v.label,a,b,e));
                    }
                    let storage=if let Some(loan)=p.intervals[c][e].state.guard {
                        assert_eq!(t.guard_binding(loan),Some(s));
                        let pointer=t.borrows[loan].into;
                        assert!(t.reaching.get(&t.graph,At::Along(e)).contents(&t.vars[pointer].key)
                            .any(|r|r.loan==loan && r.definition));
                        assert!(t.flow.loans(At::Along(e)).iter().any(|l|l.id==loan) ||
                            t.source.in_guard(t.graph.id(t.borrows[loan].made).unwrap(),_edge.to));
                        assert!(t.flow.certainty(&t.graph,pointer,At::Along(e)).whole());
                        pointer
                    } else {s};
                    if !t.flow.certainty(&t.graph,storage,At::Along(e)).stored {
                        self.flag(t,"4.after-scope",(&v.label,a,b,e));
                    }
                }
            }
            for part in &col.strand {
                use rustviz_words::{State,Stretch};
                *self.totals.entry("strand sections".into()).or_default()+=1;
                let range=part.above+1..=part.below;
                let gaps=t.source.gaps.range(range).next().is_some();
                let inside=matches!(part.line.stretch,Stretch::Inside {above,below}
                    if (above,below)==(part.above,part.below) && !gaps);
                if part.points.is_empty() || part.line.mark().text().len()!=usize::from(!inside) ||
                    part.above>=part.below || !gaps && matches!(part.line.stretch,Stretch::Here(_)) {
                    self.flag(t,"5.strand",(&v.label,part.above,part.below));
                }
                if let Stretch::Here(State::Reference{to,..})=&part.line.stretch {
                    for &at in &part.points {
                        let st=t.state(s,at);
                        if !st.value.whole() || st.target.one().is_none_or(|p| t.vars[p].name!=*to) {
                            self.flag(t,"7.strand-target",(&v.label,part.above,part.below,at));
                        }
                    }
                }
            }
            for gap in &d.unlined { self.flag(t,"5.gap",(&v.label,gap)); }
        }
        for a in &picture.arrows {
            for tip in [a.from,a.to] {
                match tip {
                    End::Call(n) => {
                        calls.insert(n);
                        if t.steps[n].invocation().is_none() {self.flag(t,"6.orphan-sign",n);}
                    }
                    End::Dot(c,i) => if !picture.columns.get(c).is_some_and(|col| i<col.dots.len()) {
                        self.flag(t,"2.missing-end",(c,i));
                    }
                    End::Caller => if !t.vars[0].returns_to_caller() {
                        self.flag(t,"1.initializer-caller",a.at);
                    }
                    End::Expression{..} => if a.to!=End::Caller {
                        self.flag(t,"2.expression-without-caller",a.at);
                    }
                }
            }
            if a.via.len()!=a.mark.causes.len() {
                self.flag(t,"2.route-count",(a.at,a.via.len(),a.mark.causes.len()));
            }
            for (r,via) in a.mark.causes.iter().zip(&a.via) {
                let ok=match r.fact {
                    Key::Access(i)=>t.routes.paths.get(&i)
                        .map_or(via.is_empty(), |rs| rs.iter().any(|rt| rt.via.as_slice()==via.as_slice())),
                    _=>via.is_empty(),
                };
                if !ok {self.flag(t,"2.changed-route",r.fact);}
            }
            for r in &a.mark.causes {
                transfers.entry(r.fact).or_default().push(a);
                let seen=!seen_transfers.insert((r.fact,a.from,a.to));
                if let Key::End(i)=r.fact {
                    // A shared drop has one MIR edge, but a separate
                    // return arrow and two dots on every drawn exit.
                    let occurrence=(r.fact,r.jump);
                    if !returned.insert(occurrence) {self.flag(t,"2.duplicate",occurrence);}
                    if !expected_returns.remove(&occurrence) {self.flag(t,"2.wrong-exit",occurrence);}
                    if !matches!(a.what,What::Back{..}) {self.flag(t,"2.end-kind",i);}
                    if r.data.possible() && r.data.forks().next().is_none() {self.flag(t,"2.no-choice",occurrence);}
                    let lender=if let End::Dot(c,j)=a.to {picture.columns[c].drawn.dots[j].row} else {r.row};
                    for tip in [a.from,a.to] {
                        if let End::Dot(c,j)=tip {
                            let col=&picture.columns[c];
                            let dot=&col.dots[j];
                            // The holder may stop at the choice, on a row of
                            // its own with other ways through it.
                            let apart=col.drawn.dots[j].row!=lender;
                            if !dot.causes.iter().any(|x|x.site==r.site && (apart || x==r)) {
                                self.flag(t,"2.unrelated-dot",(tip,occurrence));
                            }
                            if !apart && dot.following.get(&i)!=a.mark.following.get(&i) {
                                self.flag(t,"2.different-continuation",(tip,occurrence));
                            }
                        }
                    }
                } else if seen {self.flag(t,"2.duplicate",r.fact);}
            }
            if a.mark.causes.is_empty() { self.flag(t,"2.orphan",a.at); }
            let dup_loans = a.mark.text().duplicate_loan_starts();
            if !dup_loans.is_empty() {
                self.flag(t,"2.duplicate-loan-start",(a.at,dup_loans));
            }
        }
        for missing in expected_returns {self.flag(t,"1.missing-return-visit",missing);}
        let hidden:BTreeSet<_>=p.hidden.entries.iter().map(|(_,e)|e.fact)
            .chain(p.hidden.arrows.iter().map(|(_,a)|a.site.fact)).collect();
        let mut omitted_calls=BTreeSet::new();
        for (why,a) in &p.hidden.arrows {
            let (from,to)=a.transfer.ends();
            for tip in [from,to] {
                if let Tip::Call(n)=tip {omitted_calls.insert(*n);}
            }
            *self.totals.entry(format!("omitted.arrow.{why:?}")).or_default()+=1;
        }
        for pin in p.ledger.pins() {
            let v=&t.vars[pin.slot];
            if v.storage==Storage::Return || v.storage==Storage::Capture && v.parent.is_none() && pin.tag=="param" { continue; }
            if v.field && !events.contains(&(pin.slot,pin.why.fact)) {
                self.flag(t,"7.field-dot",(&v.label,pin.why.fact));
            }
            if !events.contains(&(super::plan::owner(t,pin.slot),pin.why.fact)) {
                self.flag(t,"3.no-dot",(&v.label,pin.why.fact));
            }
        }
        for link in &p.ledger.arrows {
            if let Some(arrows)=transfers.get(&link.site.fact) {
                let (&from,&to)=link.transfer.ends();
                for &a in arrows {
                    for (tip,end) in [(from,a.from),(to,a.to)] {
                        if let Tip::Call(n)=tip {
                            if matches!(end,End::Call(m) if t.call_origin(m)==t.call_origin(n)) {
                                calls.insert(n);
                            } else {
                                self.flag(t,"6.wrong-sign",(link.site.fact,tip,end));
                            }
                        }
                        if let Tip::Column(slot,_)=tip {
                            if t.vars[slot].field && arrows.len()==1 && !matches!(end,End::Dot(c,_) if picture.columns[c].slot==slot) {
                                self.flag(t,"7.field-arrow",(link.site.fact,tip,end));
                            }
                        }
                    }
                }
            }
        }
        for (s,v) in t.vars.iter().enumerate() {
            if v.parent.is_none() && v.storage==Storage::Argument && !hidden.contains(&Key::Entry(s)) &&
                transfers.remove(&Key::Entry(s)).is_none() { self.flag(t,"1.parameter",&v.label); }
        }
        // A scratch store can be hidden, while the arrival of the call's
        // result in a named place still needs its arrow.
        for (n,step) in t.steps.iter().enumerate() {
            if step.adjustment() {
                // Every MIR input must pass through this adjustment.
                // It cannot have a separate sign or be an arrow end.
                for (index,u) in step.uses.iter().enumerate() {
                    if !matches!(u.op,Operation::Borrow|Operation::Copy|Operation::Move) {continue;}
                    let i=Input {at:n,index};
                    let routes=&t.routes.paths[&i];
                    if routes.iter().any(|path| path.via.first()!=Some(&i) || path.to==Sink::Call(n) ||
                        (routes.len()==1 && Some(path.to)!=t.routes.result(n))) || calls.contains(&n) {
                        self.flag(t,"6.adjustment",(n,i,routes,t.routes.result(n)));
                    }
                }
                *self.totals.entry("calls.adjustment".into()).or_default()+=1;
            }
            if let Some(call)=step.invocation() {
                // A call is owed a sign if it exchanges a value with
                // the page. A constant operand has no source column.
                let effects=step.uses.iter().enumerate().filter_map(|(index,u)|{
                    let gives=u.op==Operation::Store && step.form!=Form::Diverge && !t.vars[u.slot].ty.unit;
                    let takes=matches!(u.op,Operation::Move|Operation::Copy|Operation::Borrow);
                    (gives||takes).then_some(Key::Access(Input{at:n,index}))
                }).collect::<Vec<_>>();
                let category=if calls.contains(&n) {
                    "calls.signed"
                } else if effects.is_empty() {
                    "calls.no-transfer"
                } else if effects.iter().all(|key|hidden.contains(key)) && omitted_calls.contains(&n) {
                    "calls.hidden"
                } else {
                    self.flag(t,"6.no-sign",(n,&call.name,t.source.sites[n].generated,effects));
                    "calls.missing"
                };
                *self.totals.entry(category.into()).or_default()+=1;
            }
            if step.invocation().is_some() && step.form!=Form::Diverge
                && step.dest().is_some_and(|s|!t.vars[s].ty.unit && !t.vars[s].static_address())
                && t.routes.results[n].len()>1
            {
                for k in 0..t.routes.results[n].len() {
                    let key=Key::Delivery(n,k);
                    if !hidden.contains(&key) && transfers.remove(&key).is_none() {
                        self.flag(t,"1.result",(key,&t.routes.results[n][k]));
                    }
                }
            }
            for (index,u) in step.uses.iter().enumerate() {
                let input=Input {at:n,index};
                let key=Key::Access(input);
                // Independently recognize the initial assignment from
                // an unnamed field of the environment. The outer
                // argument and this binding have one incoming arrow.
                if u.op==Operation::Store && step.form==Form::Assign && t.source.bindings.contains_key(&u.slot) {
                    let mut operands=step.inputs();
                    if let (Some(src),None)=(operands.next(),operands.next()) {
                        let v=&t.vars[src.slot];
                        if matches!(src.op,Operation::Move|Operation::Copy) &&
                            v.storage==Storage::Capture && v.captured.is_none() && v.root()==1 &&
                            matches!(v.key.projection.as_slice(),[rustviz_words::Part::Field(_)]) {
                            let arrow=transfers.remove(&key).and_then(|v|v.into_iter().next());
                            if !t.source.parameters.contains(&n) || hidden.contains(&key) ||
                                !arrow.is_some_and(|a| a.from==End::Caller && a.at==n &&
                                    matches!(a.to,End::Dot(c,_) if picture.columns[c].slot==u.slot) &&
                                    a.mark.causes.iter().any(|r| r.fact==key &&
                                        matches!(appearance(r),Appearance::Transfer("param",_,
                                            rustviz_words::Passage::Parameter {from:Tip::Caller,to,..})
                                            if to.at==Tip::Column(u.slot,n)))) {
                                self.flag(t,"1.forwarded-parameter",(input,u,src));
                            } else {
                                *self.totals.entry("parameters.forwarded".into()).or_default()+=1;
                            }
                        }
                    }
                }
                if hidden.contains(&key) { continue; }
                if u.op==Operation::Store && u.slot==0 && t.vars[0].static_item() &&
                    step.form!=Form::Diverge && !events.contains(&(0,key)) {
                    self.flag(t,"1.static-receipt",input);
                }
                if u.op==Operation::Store && (step.invocation().is_some() || t.vars[u.slot].returns_to_caller() && !t.routes.forwarded.contains(&n))
                    && step.form!=Form::Diverge &&
                    !t.vars[u.slot].ty.unit {
                    if step.invocation().is_some() && t.routes.results[n].len()>1 {
                        continue;
                    }
                    if transfers.remove(&key).is_none() { self.flag(t,"1.result",(input,t.routes.result(n))); }
                    continue;
                }
                match u.op {
                    Operation::Move | Operation::Copy | Operation::Borrow => {
                        if u.slot==0 && step.form==Form::Return {continue;}
                        let routes=&t.routes.paths[&input];
                        if u.op!=Operation::Borrow && routes.len()>1 {
                            self.flag(t,"2.multi-non-borrow",(input,u,routes));
                        }
                        if (u.op==Operation::Borrow || routes.iter().any(|r| r.to!=Sink::Read)) && transfers.remove(&key).is_none() {
                            self.flag(t,"1.operand",(input,u,routes));
                        }
                    }
                    Operation::Read | Operation::Address | Operation::Inspect | Operation::Begin |
                    Operation::Close | Operation::Mention | Operation::Store | Operation::Drop | Operation::Check => {}
                }
            }
        }
        for (i,end) in t.relations.ends.iter().enumerate() {
            let loan=&t.borrows[end.loan];
            if !loan.tracked || loan.guard.is_some() || loan.made==t.graph.at(end.at) ||
                hidden.contains(&Key::End(i)) || matches!(t.limits.calls.get(&loan.id),Some(CallLimit::Within{..})) {continue;}
            if let [from]=&t.limits.ends[i].last[..] {
                // A release at Drop requires the origin at that
                // instruction. The owner can be drop-live even if
                // the destructor block is on a different variant.
                let root=t.vars[*from].root();
                let owner=t.destruction.get(&end.at).is_some_and(|d|d.place==*from &&
                    !d.blocks.is_empty() && end.last.contains(&root) &&
                    t.relations.reasons(end.at).any(|k|k.loan==end.loan && k.by==root && k.for_drop) &&
                    (d.frequency!=Frequency::Never || t.limits.ends[i].drop.is_none()));
                if *from!=loan.place && (!t.vars[*from].temporary() || owner)
                    && transfers.remove(&Key::End(i)).is_none() {
                    self.flag(t,"1.back",(i,*from,loan.place));
                }
            }
        }
        for (f,_) in transfers { self.flag(t,"2.orphan",f); }
    }
}

#[cfg(test)]
impl Plan {
    pub(crate) fn checked_structure(&self,t:&Table,picture:&Picture)->BTreeMap<String,usize> {
        let mut check=Audit::default();
        check.body(t,self,picture);
        check.totals
    }
}
