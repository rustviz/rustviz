//! One dot can cover several evaluations. Quantify each action over
//! their visits before attaching any claim to the dot or its arrows.
use super::*;
use super::super::{plan::Plan,visits::Work};
use rustviz_words::{Case,Fork};

type PlaceOnDot=(usize,usize,Key,Option<Point>);

#[derive(Clone,Default)]
pub(super) struct Choices {
    pub(super) transfers:BTreeMap<Action,Fork>,
    pub(super) through:BTreeMap<(Key,Option<Point>),Fork>,
    consequences:BTreeMap<(Key,Option<Point>),Action>,
    // Each contribution keeps its own exit even where the caption
    // describes their effect on the common dot.
    joint:BTreeMap<PlaceOnDot,Fact<Tip>>,
    individual:BTreeMap<PlaceOnDot,Fact<Tip>>,
}

/// The same transfer can arrive at one destination through several
/// arms. Two calls can also make the same use of a receiver,
/// unless the dot shows the intervals of two different loans.
fn equivalent(t:&Table,ends:&BTreeSet<usize>,a:&Reason,b:&Reason)->bool {
    let (Fact::Event {what:first,when,..},Fact::Event {what:second,when:w,..})=(&a.data,&b.data) else {return false};
    if when!=w {return false}
    match (a.fact,b.fact) {
        (Key::End(i),Key::End(j))=>return t.relations.ends[i].loan==t.relations.ends[j].loan &&
            a.data.ending()==b.data.ending(),
        _=>()
    }
    // The same transfer in a later statement cannot witness
    // either branch of the earlier statement on this line.
    if matches!(meaning(a),Some(Meaning::Give(..)|Meaning::Receipt(_))) &&
        t.source.ops.enclosing[a.at]!=t.source.ops.enclosing[b.at] {return false}
    match (meaning(a),meaning(b)) {
        (Some(Meaning::Receipt(x)),Some(Meaning::Receipt(y)))=>same_supply(t,(a,x),(b,y)),
        (Some(x @ Meaning::Lend(_,_,_,By::Call(_),_)),Some(y))=>{
            let ends_here=|e:&Event<Tip>|matches!(e,Event::Transfer(Passage::Lend{from,..})
                if from.value.number().is_some_and(|i|ends.contains(&i)));
            x==y && (t.same_origin(a.at,b.at) || !ends_here(first) && !ends_here(second))
        }
        (Some(x),Some(y))=>x==y,
        _=>false,
    }
}


/// One occurrence before row contraction. The same visit order
/// decides whether two actions can be seen and which comes first.
struct Item {
    reason:Reason,
    class:usize,
    effect:usize,
    when:Option<Case>,
    path:[usize;2],
}
impl Item {
    // All visits that leave this scope witness the same exit.
    // A move out of the owner, however, is incompatible with
    // the destruction of the value on another visit.
    fn pair(&self,other:&Self)->(usize,usize) {
        let id=if matches!(self.event(),Event::Leaves{..}) {other.class} else {other.effect};
        (self.class,id)
    }
    fn action(&self)->Action {
        action(&self.reason)
    }
    fn key(&self,c:usize,row:usize)->PlaceOnDot {
        (c,row,self.reason.fact,self.reason.jump)
    }
    fn split(&self,t:&Table,other:&Self)->Option<Fork> {
        t.source.forks.normal(&t.graph,&self.path,&other.path)
    }
    fn event(&self)->&Event<Tip> {
        let Fact::Event{what,..}=&self.reason.data else {unreachable!()};
        what
    }
    // The Drop terminator itself can be on the common tail.
    // A move of the old value and its destruction are alternatives
    // when the move is what clears this drop flag.
    fn prevents_drop(&self,t:&Table,drop:&Self)->Option<Fork> {
        let Key::Cleanup(i)=drop.reason.fact else {return None};
        let Event::Destruction(Destruction::Old {
            frequency:rustviz_words::Frequency::Conditional(proof),..
        })=drop.event() else {return None};
        let Event::Transfer(Passage::Give{method:Method::Move,..})=self.event() else {return None};
        let Key::Access(input)=self.reason.fact else {return None};
        let c=&t.cleanup[i];
        c.inputs.iter().flat_map(|&at|t.flow.moves(&t.graph,&t.vars,c.place,at))
            .any(|m|m.at==t.graph.at(input.at) && m.operand==t.operand(input).slot &&
            m.place==c.place).then_some(*proof)
    }
    // The scope can end on every way while the value is dropped
    // on just one. The noun comes from the destruction that occurs.
    fn outcome(&self,t:&Table,other:&Self)->Option<Fact<Tip>> {
        let Event::Leaves{what,then,..}=self.event() else {return None};
        let Event::Leaves{what:who,then:skip,..}=other.event() else {return None};
        if what!=who || self.reason.jump==other.reason.jump ||
            !matches!(then,ScopeDrop::Dropped{..}|ScopeDrop::IfPresent(_)) ||
            matches!(skip,ScopeDrop::Dropped{..}) {return None}
        let fork=match (then,skip) {
            (ScopeDrop::IfPresent(x),_)|(_,ScopeDrop::IfPresent(x))=>*x,
            _=>self.split(t,other)?,
        };
        let mut merged=self.reason.data.clone();
        if let Fact::Event {what:Event::Leaves{then,..},..}=&mut merged {
            *then=ScopeDrop::IfPresent(fork);
        }
        Some(merged)
    }
}

struct Release {
    action:Action,
    proof:Fork,
}

impl Occurrences {
    pub fn settle(&mut self,t:&Table,work:&Work,plan:&Plan,drawn:&[lines::Drawn]) {
        let mut choices=Choices::default();
        let mut releases=Vec::new();
        for (c,d) in drawn.iter().enumerate() {
            // Separate graph endpoints can share a single painted dot.
            // Preserve both endpoints for the arrows.
            let mut dots=BTreeMap::new();
            for dot in &d.dots {
                let key=(dot.row,dot.lane,dot.falls,dot.unrun);
                let (pins,nodes)=dots.entry(key).or_insert_with(||(BTreeSet::new(),BTreeSet::new()));
                pins.extend(dot.marks.iter().copied());
                nodes.extend(dot.nodes.iter().copied());
            }
            for ((row,_,_,_),(marks,nodes)) in dots {
                if marks.len()>1 {self.compare(t,work,plan,c,row,&marks,&nodes,&mut choices,&mut releases);}
            }
        }
        // Every mark says that the loan ends. Each contribution
        // names just one way of ending it, through one holder.
        for group in releases {
            if !group.iter().any(|r|choices.transfers.contains_key(&r.action)) {continue}
            for r in group {
                choices.through.insert((r.action.0,r.action.2),r.proof);
                choices.transfers.remove(&r.action);
            }
        }
        self.chosen=choices;
    }

    fn compare(&self,t:&Table,work:&Work,plan:&Plan,c:usize,row:usize,marks:&BTreeSet<(usize,Option<Point>)>,nodes:&BTreeSet<Point>,
               choices:&mut Choices,returns:&mut Vec<Vec<Release>>) {
        let ends=marks.iter().filter_map(|&(pin,_)|match plan.pins[c][pin].fact {
            Key::End(i)=>Some(t.relations.ends[i].loan),
            _=>None,
        }).collect();
        let mut items=Vec::<Item>::new();
        let mut visits=Vec::new();
        for &(pin,jump) in marks {
            let reason=&plan.pins[c][pin];
            if matches!(reason.fact,Key::Entry(_)) {continue}
            let node=plan.graph.columns[c].marks[pin].node;
            let r=self.on_row(t,reason.clone(),row,jump);
            let r=self.qualify(t,r,Spot::dot(reason),row,nodes);
            let Fact::Event{when,..}=r.data else {continue};
            // Follow the conditional edge itself. The common
            // successor alone cannot identify that edge.
            let point=if t.source.separate_introduction(r.at) {r.at} else {r.supplier.unwrap_or(r.at)};
            let (a,b,n)=if let Some(j)=jump {
                    let (from,to)=t.source.jump_path(&t.graph,j);
                    (from,to,node)
                }
                else if let Some(e)=r.way {
                    let w=t.graph.edges[e];
                    (w.from,w.to,plan.graph.cuts.get(&e).copied().unwrap_or(w.to))
                } else {(point,point,point)};
            let block=|n|t.graph.at(n).block.as_u32() as usize;
            let path=[block(a),block(b)];
            let class=items.iter().find(|q|equivalent(t,&ends,&q.reason,&r))
                .map_or(items.len(),|q|q.class);
            let choice=|t:&Table,r:&Reason| match r.fact {
                Key::End(i) if t.limits.ends[i].missing_on.is_some()=>r.way,
                _=>None,
            };
            let effect=match &r.data {
                // A choice can skip a use and still end the loan.
                // Keep that edge distinct from the subsequent
                // uses which lead to the same conclusion.
                _ if matches!(r.fact,Key::End(_))=>items.iter().position(|q|
                    q.class==class && choice(t,&q.reason)==choice(t,&r)).unwrap_or(items.len()),
                Fact::Event{what:s @ Event::Leaves{..},..}=>items.iter()
                    .position(|q|q.class==class && q.event()==s).unwrap_or(items.len()),
                _=>class,
            };
            visits.push(work.rank(n,jump).or_else(||work.rank(node,jump)));
            items.push(Item {reason:r,class,effect,when,path});
        }
        if items.len()<2 {return}
        let before=work.preceding(&visits);
        let together=|i:usize,j:usize|visits[i].is_none() || visits[j].is_none() ||
            visits[i]==visits[j] || before[i].contains(&j) || before[j].contains(&i);
        let mut compatible=BTreeSet::new();
        for (i,a) in items.iter().enumerate() {
            for (j,b) in items[..i].iter().enumerate() {
                if together(i,j) {
                    compatible.insert(a.pair(b));
                    compatible.insert(b.pair(a));
                }
            }
        }
        let mut joint=BTreeMap::new();
        let mut releases=BTreeMap::<_,Vec<_>>::new();
        for (i,a) in items.iter().enumerate() {
            let mut proof=None;
            let mut end=None;
            for (j,b) in items.iter().enumerate() {
                if a.when!=b.when {continue}
                if a.class==b.class {
                    // Membership in the class answers whether the
                    // scope ends. Compare its outcomes per visit. A
                    // StorageDead can share one of several drops.
                    if !together(i,j) {
                        if let Some(outcome)=a.outcome(t,b) {joint.entry(a.class).or_insert(outcome);}
                    }
                    if end.is_none() && a.reason.fact!=b.reason.fact &&
                        matches!(a.reason.data.ending(),Some(EndCause::Every)) && !together(i,j) {
                        end=a.split(t,b);
                    }
                    continue
                }
                if proof.is_none() && !a.reason.data.possible() {proof=a.prevents_drop(t,b);}
                if compatible.contains(&a.pair(b)) {continue}
                if binding(t,&a.reason).is_some() && binding(t,&b.reason).is_none() {continue}
                if proof.is_none() && !a.reason.data.possible() {proof=a.split(t,b);}
            }
            if let Some(proof)=end {
                releases.entry(a.class).or_default().push(Release {action:a.action(),proof});
            }
            if let Some(proof)=proof {choices.transfers.entry(a.action()).or_insert(proof);}
        }
        returns.extend(releases.into_values().filter(|rs|rs.len()>1));
        choices.replacements(t,c,row,&items);
        for a in &items {
            if let Some(merged)=joint.get(&a.class) {
                let mut answer=merged.clone();
                // A third alternative may skip the exit altogether.
                if let (Some(&proof),Fact::Event {may,..})=(choices.transfers.get(&a.action()),&mut answer) {
                    *may=rustviz_words::Certainty::Possible(proof);
                }
                choices.joint.insert(a.key(c,row),answer);
            } else if !joint.is_empty() && matches!(a.event(),Event::Destruction(Destruction::Part{..})) {
                choices.individual.insert(a.key(c,row),a.reason.data.clone());
            }
        }
    }

    pub fn consequence(&self,r:&Reason)->bool {
        self.chosen.consequences.contains_key(&(r.fact,r.jump))
    }

    pub fn linked(&self,old:&Reason,write:&Reason)->bool {
        self.chosen.consequences.get(&(old.fact,old.jump))==
            Some(&action(write))
    }

    pub fn on_dot(&self,t:&Table,r:Reason,column:usize,dot:&lines::Dot)->Reason {
        let key=(column,dot.row,r.fact,r.jump);
        let spot=Spot::dot(&r);
        let mut r=self.qualify(t,r,spot,dot.row,&dot.nodes);
        if let Some(ending)=self.chosen.joint.get(&key) {
            r.site.individual=Some(Box::new(std::mem::replace(&mut r.data,ending.clone())));
        } else if let Some(item)=self.chosen.individual.get(&key) {
            r.site.individual=Some(Box::new(item.clone()));
        }
        r
    }
}

impl Choices {
    /// A replacement can become conditional only when comparing
    /// separate evaluations. Bind the consequence to the receipt
    /// of the very next instruction after the old value's Drop.
    fn replacements(&mut self,t:&Table,c:usize,row:usize,items:&[Item]) {
        let mut drops=Vec::new();
        for a in items {
            if !self.transfers.contains_key(&a.action()) ||
                !matches!(a.event(),Event::Destruction(Destruction::Old{
                    frequency:rustviz_words::Frequency::Always,..})) {continue}
            let Key::Cleanup(i)=a.reason.fact else {continue};
            let Some(at)=replacement(t,i) else {continue};
            let writes=items.iter().filter(|w|w.reason.at==at && w.reason.jump==a.reason.jump &&
                self.transfers.contains_key(&w.action()) &&
                matches!(w.event(),Event::Store(_)|Event::Change{..})).collect::<Vec<_>>();
            let [write]=writes[..] else {continue};
            // "If it does" must hold for every witness of this
            // antecedent. A receipt with several inputs needs the
            // operation-wide check before it can support that claim.
            if items.iter().any(|w|w.class==write.class && w.action()!=write.action()) {continue}
            self.consequences.insert((a.reason.fact,a.reason.jump),write.action());
            drops.push(a);
        }
        // A solid triangle asserts a drop, without naming which
        // place. Prove that separately over the whole expression.
        if drops.len()<2 {return}
        let points=drops.iter().map(|a|a.reason.at).collect::<Vec<_>>();
        let Some(op)=t.source.ops.enclosing[points[0]] else {return};
        if t.exactly_once(op,&points) {
            for a in drops {self.individual.insert(a.key(c,row),a.reason.data.clone());}
        }
    }
}
