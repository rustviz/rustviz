//! A row of evidence has a key and typed facts. There is no slot for a
//! caption or an optional arrow. The same fact supplies both the marks
//! and their explanation.
use crate::checker::*;
use rustviz_words::{Event, Fact, How, Method, Passage, Stretch};
use serde::Serialize;
use std::collections::BTreeMap;

pub(crate) use rustviz_page::plan::{Evidence,Key,Reason,Tip,What};

pub(super) fn written(t:&Table,key:Key,n:Point)->Option<rustviz_page::plan::Piece> {
    use rustviz_words::Part;
    let src=&t.source;
    let site=&src.sites[n];
    let (span,end)=match key {
        Key::Entry(s)|Key::Header(s)|Key::Strand {slot:s,..}|Key::Line(s,_)=>{
            (src.column_span(&t.vars[s]),false)
        }
        Key::Issue(i) if t.internal_guard(i)=>(t.graph.nodes[n].span,false),
        Key::Field(_,s)=>{
            let owner=t.steps[n].dest().unwrap();
            let projection=&t.vars[s].key.projection;
            let field=match projection.get(t.vars[owner].key.projection.len()) {
                Some(Part::Field(i))=>src.component(n,*i),
                _=>None,
            };
            (field.unwrap_or(site.span),false)
        }
        Key::Access(i) if i.at==n && t.steps[n].form==Form::Aggregate => {
            let step=&t.steps[n];
            let field=match step.uses.get(i.index).map(|u|u.op) {
                Some(Operation::Move|Operation::Copy)=>{
                    let ordinal=step.uses[..i.index].iter()
                        .filter(|u|matches!(u.op,Operation::Move|Operation::Copy)).count();
                    match step.components.get(ordinal).and_then(|p|p.last()) {
                        Some(&Part::Field(f))=>src.struct_base_field(n,f),
                        _=>None,
                    }
                }
                _=>None,
            };
            (field.unwrap_or_else(|| src.operand(n)),false)
        }
        _ if site.position==Position::ScopeEnd=>(site.span,true),
        Key::End(i) => {
            let loan = &t.borrows[t.relations.ends[i].loan];
            let made = t.graph.id(loan.made);
            (src.release_operand(n, made), false)
        }
        _=>(src.operand(n),false),
    };
    src.piece(span,end)
}

pub(super) fn evidence(t:&Table, fact:Key, at:Point, way:Option<Way>) -> Evidence {
    let (row,arms)=t.source.event(at,way);
    Evidence {supplier:None,copied:None,piece:written(t,fact,at),entering:false,sign:None,interval:None,fact,at,way,arms,row,jump:None}
}
pub(super) fn crossing(t:&Table,fact:Key,way:Way) -> Evidence {
    let mut site = evidence(t, fact, t.graph.edges[way].to, Some(way));
    site.row = t.source.entrance(&t.graph, way);
    if let Some(piece) = t.source.entrance_piece(&t.graph, way) {
        site.entering = true;
        site.piece = Some(piece);
    }
    site
}
pub(super) fn call_result_piece(t:&Table, call_n:Point, target:Tip) -> Option<rustviz_page::plan::Piece> {
    let call = t.steps[call_n].invocation()?;
    let route = t.routes.results[call_n].iter().find(|r| match target {
        Tip::Column(slot, at) => r.to == Sink::Place(slot) && r.at(call_n) == at,
        Tip::Caller => r.to == Sink::Caller,
        _ => false,
    });
    if let Some(r) = route {
        if let Some(imp) = r.via.iter().find(|i| {
            t.steps[i.at].invocation().is_some()
                && t.steps[i.at].dest().is_some_and(|d| t.source.implicit(i.at, &t.vars[d]))
        }) {
            return t.source.piece(t.source.sites[imp.at].span, false);
        }
        let shared = matches!(target, Tip::Column(slot, at) if t.routes.suppliers(at, slot).len() > 1);
        let at = r.at(call_n);
        let own = t.source.operand(at);
        let extracted = r.via.iter().any(|i| !t.vars[t.operand(*i).slot].key.projection.is_empty());
        if !shared && !call.expression.overlaps(own) && (extracted || t.source.row(at) != t.source.row(call_n)) {
            return t.source.piece(own, false);
        }
    }
    t.source.piece(call.expression, false)
}

fn decorate_call(t:&Table, site:&mut Evidence, p:&Passage<Tip>) {
    let (from,to)=p.ends();
    let extra=match p { Passage::Lend { also, .. } => also.as_slice(), _ => &[] };
    if let Some(call)=[from,to].into_iter().chain(extra).find_map(|tip|match tip {
        Tip::Call(n)=>t.steps[*n].invocation(),_=>None
    }) {
        let (name,span)=call.spelling();
        let token = t.source.piece(span, false);
        site.sign = Some(rustviz_page::plan::Sign { name: name.to_owned(), token });
        use rustviz_words::{Duration, Then};
        site.piece=match p {
            Passage::Lend {..} | Passage::Give {..} => {
                // A loan which can outlast a call begins at the
                // borrowing expression even in a single-argument call.
                let precise=matches!(p,Passage::Lend {
                    duration:Duration::Borrow {then:Then::Made | Then::For(_),..}, ..
                }) && token.zip(site.piece).is_some_and(|(sign, arg)|sign.1<=arg.0);
                t.source.input_piece(call,t.graph.nodes[site.at].span,precise)
            }
            Passage::Result { from: Tip::Call(call_n), to, .. } => call_result_piece(t, *call_n, to.at),
            _=> t.source.piece(call.expression,false),
        };
    }
}

pub(super) fn event(t:&Table,mut site:Evidence,what:Event<Tip>) -> Reason {
    // The point of the call identifies the result. The occurrence
    // of its receipt belongs to the binding that receives it.
    if let Event::Transfer(Passage::Result {from, to, ..})=&what {
        match to.at {
            Tip::Column(_, at) => t.source.receipt(&mut site.arms, at),
            Tip::Caller => if let Tip::Call(n) = from {
                if let Some(r) = t.routes.results[*n].iter().find(|r| r.to == Sink::Caller) {
                    let at = r.at(*n);
                    if at != *n { t.source.receipt(&mut site.arms, at); }
                }
            }
            _ => {}
        }
    }
    if let Event::Transfer(p)=&what {
        decorate_call(t,&mut site,p);
    }
    let when=t.source.lane(&site.arms,site.at);
    Reason { site,data:Fact::Event {what,when,may:rustviz_words::Certainty::Certain} }
}

/// The one table of appearances. A new fact or transfer kind requires a
/// choice here. For a transfer, the arrow is the very same passage as
/// the one whose two ends are used for the dots.
pub(super) enum Appearance<'a> {
    Dot(&'static str),
    Transfer(&'static str, What, &'a Passage<Tip>),
    Rule,
    Line,
}
/// A shared exit can be entered on different jumps.
pub(super) fn placed(mut r:Reason,t:&Table,jump:Option<Point>) -> Reason {
    r.site.jump=jump;
    if let Some(n)=jump {
        r.site.entering = false;
        r.site.piece=t.source.piece(t.source.sites[n].span,false);
    }
    if let Fact::Event {when,..}=&mut r.data {
        *when=t.source.occurrence(&mut r.site.arms,r.site.at,jump)
            .and_then(|id|t.source.arms[id].lane);
    }
    r
}

pub(super) fn appearance(r:&Reason) -> Appearance<'_> {
    use rustviz_words::{Destruction,Frequency,ScopeDrop,State};
    use Appearance::*;
    match &r.data {
        Fact::Rule(_) => Rule,
        Fact::State(Stretch::Here(State::Guard{..})) if matches!(r.fact,Key::Access(_)|Key::Issue(_)) => Dot("guard"),
        Fact::State(Stretch::Here(State::Empty { .. })) if matches!(r.fact,Key::Access(_)) => Dot("declare"),
        Fact::State(_) if matches!(r.fact,Key::Entry(_)) => Dot("param"),
        Fact::State(_) => Line,
        Fact::Event {what,..} => match what {
            Event::Transfer(p) => match p {
                Passage::Give {method:Method::Move,..} => Transfer("move",What::Move,p),
                Passage::Give {method:Method::Copy,..} => Transfer("copy",What::Copy,p),
                Passage::Lend {from,..} => Transfer("lend",What::Lend {mutable:from.value.how()==How::Mutable},p),
                Passage::Back {to,..} => Transfer("back",What::Back {mutable:to.value.how()==How::Mutable},p),
                Passage::Parameter {..} => Transfer("param",What::Move,p),
                Passage::Result {method:Method::Move,..} => Transfer("init",What::Move,p),
                Passage::Result {method:Method::Copy,..} => Transfer("init",What::Copy,p),
            },
            Event::Store(_) => Dot("init"),
            Event::Inspect {..} => Dot("test"),
            Event::Change {..} => Dot("change"),
            Event::End {..} => Dot("back"),
            Event::Leaves {then,..} => Dot(match then {
                ScopeDrop::None=>"scope",
                ScopeDrop::Dropped {..}=>"drop",
                ScopeDrop::IfPresent(_)=>"drop-if",
                ScopeDrop::Moved {..}|ScopeDrop::Partial {..}=>"never",
            }),
            Event::Destruction(d) => Dot(match d {
                Destruction::Part {frequency:Frequency::Always,..} => "drop",
                Destruction::Part {frequency:Frequency::Conditional(_),..} => "drop-if",
                Destruction::Old {frequency:Frequency::Always,..} => "old",
                Destruction::Old {frequency:Frequency::Conditional(_),..} => "old-if",
            }),
            Event::Address {..} => Dot("raw"),
            Event::UntilDrop {..} => Dot("lend"),
        },
    }
}

#[derive(Clone,Debug)]
pub(crate) struct Pin<'a> {
    pub slot:Slot,
    pub at:Point,
    pub tag:&'static str,
    pub why:&'a Reason,
}

#[derive(Debug, Serialize)]
pub(crate) struct Entry {
    pub fact: Key,
    pub slot: Slot,
    pub at: Point,
    pub facts: Vec<Reason>,
    pub includes: Vec<Key>,
}

impl Entry {
    pub fn new(fact:Key, at:Point, slot:Slot) -> Self {
        Self { fact, slot, at, facts:vec![], includes:vec![] }
    }
    pub fn site(&self,t:&Table) -> Evidence { evidence(t,self.fact,self.at,None) }
    pub fn event(&mut self,t:&Table,what:Event<Tip>) {self.facts.push(event(t,self.site(t),what));}
    pub fn state(&mut self,site:Evidence,s:rustviz_words::State) {
        self.facts.push(Reason {site,data:Fact::State(Stretch::Here(s))});
    }
    fn pins(&self,back:Back) -> impl Iterator<Item=Pin<'_>> {
        self.facts.iter().flat_map(move |why| {
            let pin=|slot,at,tag|Some(Pin {slot,at,tag,why});
            match appearance(why) {
                Appearance::Dot(tag) => [pin(self.slot,why.at,tag),None],
                Appearance::Transfer(tag,_,p) => match p {
                    Passage::Back {..} => {
                        let (a,b)=p.ends();
                        let named=|tip:&Tip,kind| match tip {
                            Tip::Column(s,n) => pin(*s,*n,kind),
                            Tip::Caller|Tip::Expression|Tip::Call(_) => None,
                        };
                        match back {
                            Back::Both => [named(b,tag),named(a,"gives")],
                            Back::Holder => [None,named(a,"gives")],
                            Back::Lender => [named(b,tag),None],
                        }
                    }
                    Passage::Result {to,..} if to.value.is_component() => [None,None],
                    Passage::Parameter {..}|Passage::Result {..} => match *p.ends().1 {
                        Tip::Column(s,n) => [pin(s,n,tag),None],
                        Tip::Call(_)|Tip::Expression|Tip::Caller => [None,None],
                    },
                    Passage::Give {..}|Passage::Lend {..} => [pin(self.slot,why.at,tag),None],
                },
                Appearance::Rule|Appearance::Line => [None,None],
            }
        }).flatten()
    }
}

#[derive(Debug)]
pub(crate) struct Complete;
#[derive(Debug)]
pub(crate) struct Checked;
#[derive(Debug)]
pub(crate) struct Visible {
    backs:BTreeMap<Key,Back>,
}

#[derive(Debug,Clone,Copy)]
enum Back { Both, Holder, Lender }

/// The request for an arrow is separate from the event on the column.
/// A passage into a one-use temporary still happens to the lender.
#[derive(Clone,Debug,Serialize)]
pub(crate) struct Directed {
    pub site: Evidence,
    pub when: Option<rustviz_words::Case>,
    pub transfer: Passage<Tip>,
    pub what: What,
}
impl Directed {
    pub fn reason(&self) -> Reason {
        let what=Event::Transfer(self.transfer.clone());
        Reason {site:self.site.clone(),data:Fact::Event {what,when:self.when,may:rustviz_words::Certainty::Certain}}
    }
}
impl Entry {
    fn arrows(&self, t:&Table) -> Vec<Directed> {
        let mut out = Vec::new();
        for r in &self.facts {
            let (Appearance::Transfer(_,what,p),Fact::Event {when,..})=(appearance(r),&r.data) else { continue };
            if let Passage::Lend { from, to, also, duration } = p {
                for &tip in std::iter::once(&to.at).chain(also) {
                    let transfer = Passage::Lend {
                        from: from.clone(),
                        to: rustviz_words::Located::new(tip, to.value.clone()),
                        also: vec![],
                        duration: duration.clone(),
                    };
                    let site = if also.is_empty() {
                        r.site.clone()
                    } else {
                        let mut s = self.site(t);
                        decorate_call(t, &mut s, &transfer);
                        s
                    };
                    out.push(Directed { site, when: *when, transfer, what });
                }
            } else {
                out.push(Directed { site: r.site.clone(), when: *when, transfer: p.clone(), what });
            }
        }
        out
    }
}

#[derive(Debug,Serialize)]
pub(crate) struct Ledger<Phase> {
    pub entries:Vec<Entry>,
    pub arrows:Vec<Directed>,
    #[serde(skip)] phase:Phase,
}
impl Ledger<Complete> {
    pub fn new(entries:Vec<Entry>) -> Self {Self {entries,arrows:vec![],phase:Complete}}
    /// Independently enumerate the input rows. Two copies at one point
    /// must not stand in for a missing third operand.
    pub fn check(self,t:&Table) -> Ledger<Checked> {
        use Key::*;
        let mut expected = Vec::new();
        for (n,step) in t.steps.iter().enumerate() {
            for index in 0..step.uses.len() { expected.push(Access(Input { at:n,index })); }
            if step.invocation().is_some() && step.form!=Form::Diverge
                && step.dest().is_some_and(|s|!t.vars[s].ty.unit && !t.vars[s].static_address())
                && t.routes.results[n].len()>1
            {
                expected.extend((0..t.routes.results[n].len()).map(|k|Delivery(n,k)));
            }
            if let Some(s)=step.dest().filter(|_|!step.check() && step.form!=Form::Diverge) {
                expected.extend(t.routes.fields(s).iter().map(|&f|Field(n,f)));
            }
        }
        for (d,detached) in t.detached.iter().enumerate() {
            for i in 0..detached.step.uses.len() { expected.push(OffGraph(d,i)); }
        }
        expected.extend(t.borrows.iter().map(|l| Issue(l.id)));
        expected.extend((0..t.relations.ends.len()).map(End));
        expected.extend(t.destruction.keys().copied().map(Drop));
        for (i,c) in t.cleanup.iter().enumerate() {
            expected.push(Cleanup(i));
            if c.member {expected.push(Member(i));}
        }
        expected.extend((0..t.saved.len()).map(Saved));
        expected.extend((0..t.field_ends.len()).map(FieldEnd));
        let mut actual = Vec::new();
        for entry in &self.entries {
            if !matches!(entry.fact,Entry(_)|Scope(..)) { actual.push(entry.fact); }
            actual.extend_from_slice(&entry.includes);
            for r in &entry.facts {
                assert_eq!(r.fact,entry.fact);
                if let Access(input)=r.fact {assert_eq!(entry.slot,t.operand(input).slot);}
            }
        }
        expected.sort_unstable();
        actual.sort_unstable();
        assert_eq!(expected,actual,"incomplete ledger for {}",t.name);
        let arrows=self.entries.iter().flat_map(|e|e.arrows(t)).collect();
        Ledger {entries:self.entries,arrows,phase:Checked}
    }
}
impl Ledger<Checked> {
    pub(super) fn split(self,t:&Table) -> (Ledger<Visible>,super::hide::Hidden) {
        let mut hidden=super::hide::Hidden::default();
        let mut entries=vec![];
        let mut backs=BTreeMap::new();
        for entry in self.entries {
            if let Some(reason)=super::hide::hidden(t,&entry) {
                if !super::hide::holder_only(t,&entry,reason) {
                    hidden.put(reason,entry);
                    continue;
                }
                backs.insert(entry.fact,Back::Holder);
            }
            entries.push(entry);
        }
        let omitted=hidden.entries.iter().map(|(reason,e)|(e.fact,*reason)).collect::<std::collections::BTreeMap<_,_>>();
        let mut arrows=vec![];
        for arrow in self.arrows {
            let cause=omitted.get(&arrow.site.fact).copied()
                .or_else(||super::hide::arrow(t,&arrow.transfer));
            if let Some(reason)=cause {hidden.arrows.push((reason,arrow));}
            else {
                if matches!(arrow.what,What::Back {..}) {backs.insert(arrow.site.fact,Back::Both);}
                arrows.push(arrow);
            }
        }
        (Ledger {entries,arrows,phase:Visible {backs}},hidden)
    }
}

impl Ledger<Visible> {
    pub fn pins(&self)->impl Iterator<Item=Pin<'_>> {
        self.entries.iter().flat_map(|e|e.pins(self.phase.backs.get(&e.fact).copied().unwrap_or(Back::Lender)))
    }
}
