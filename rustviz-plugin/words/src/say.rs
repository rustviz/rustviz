//! Total projection from facts to the closed list of sentences.
//! Captions and the wire claims they contain cannot be built by a caller.
use crate::claim::{Claim, Sentence};
use super::*;
use crate::claim::Ending;

fn borrowed(Lending {loan,by,may,line,indirect}:Lending) -> Claim {
    Claim::Borrowed {loan,by:by.as_slice().to_vec(),may:may.possible(),line,indirect}
}

impl MovedParts {
    fn claim(&self, may:Certainty, whole:Option<Name>, until_new:bool) -> Claim {
        Claim::MovedOut {what:self.what.as_slice().to_vec(),lines:self.lines.as_slice().to_vec(),
            may:may.possible(),whole,until_new}
    }
}

fn state(s:&State) -> Claim {
    match s.clone() {
        State::Held {what,owns,noun} => Claim::Holds {what,owns,noun},
        State::Reference {what,how,to} => Claim::IsReference {what,how,to},
        State::Carrier {what,owns,noun,borrows} => Claim::IsBorrowing {what,owns,noun,borrows:borrows.as_slice().to_vec()},
        State::Empty {what,may} => Claim::NoValue {what,may:may.possible()},
        State::Moved {first,may,whole,until_new,..} => first.claim(may,whole,until_new),
        State::Lent(reason) => borrowed(reason),
        State::Reserved {by,loan} => Claim::Reserved {by,loan},
        State::Guard {what,read_only} => Claim::Guard {what,read_only},
    }
}

impl Stretch {
    /// Successive loans can impose the same restriction. Compare all
    /// places and conditions while retaining every loan as evidence.
    pub fn same_claim(&self, other:&Self)->bool {
        fn subject(s:&State)->Claim {
            let mut claim=state(s);
            match &mut claim {
                Claim::Borrowed {loan,..} | Claim::Reserved {loan,..} => loan.number=None,
                Claim::IsBorrowing {borrows,..} => {
                    for loan in borrows {loan.number=None;}
                }
                _=>{}
            }
            claim
        }
        if let (Self::Here(State::Moved{also:a,..}),Self::Here(State::Moved{also:b,..}))=(self,other) {
            if a!=b {return false}
        }
        self==other || matches!((self,other),(Self::Here(a),Self::Here(b))
            if std::mem::discriminant(a)==std::mem::discriminant(b) && subject(a)==subject(b))
    }
}

fn receipt(r:Receipt) -> Claim {
    match r {
        Receipt::Moved {from,what} => Claim::Moves {what:from,to:To::Place(what)},
        Receipt::Copied {from,what} => Claim::CopiedTo {what:from,to:what,into:false,caller:false},
        Receipt::Borrow {by,loan,reborrow} => Claim::BorrowMade {
            by,loan,then:Then::Made,reborrow
        },
        Receipt::Into {what,noun,supply} => Claim::GetsNew {what,noun,supply},
        Receipt::Caller {noun,producer} => Claim::CallerGetsThis {noun,producer},
        Receipt::Temporary {of,noun} => Claim::ResultIsTemporary {of,noun},
    }
}
fn ends(cause:Option<EndCause>,loan:Loan) -> Claim {
    let cause=Ending::from(cause.expect("the end of a loan is told on a row"));
    Claim::BorrowEnds {cause,loans:loan.into()}
}
fn event<A>(e:Event<A>) -> Claim {
    match e {
        Event::Transfer(transfer) => match transfer {
            Passage::Give {from,to,method:Method::Move} => Claim::Moves {what:from.value,to:to.delivered.value},
            Passage::Give {from,to,method:Method::Copy} => match to.delivered.value {
                To::Caller => Claim::CopiedTo {what:from.value,to:"the caller".into(),into:false,caller:true},
                To::Place(to) => Claim::CopiedTo {what:from.value,to,into:false,caller:false},
                To::Into(f) => Claim::CopiedTo {what:from.value,to:f.into(),into:true,caller:false},
                To::Capture(kind) => Claim::CopiedTo {what:from.value,to:kind.name(),into:true,caller:false},
                To::New {noun} => Claim::CopiedIntoNew {what:from.value,noun},
            },
            Passage::Lend {from,to,duration,..} => match duration {
                Duration::Borrow {then,reborrow,shared:None} => Claim::BorrowMade {by:to.delivered.value,loan:from.value,then,reborrow},
                Duration::Borrow {reborrow,shared:Some(_),..} => Claim::BorrowMade {by:By::ThisLine,loan:from.value,then:Then::Made,reborrow},
                Duration::Reserved => Claim::Reserved {by:to.delivered.value,loan:from.value},
            },
            Passage::Back {from,to} => ends(from.value,to.value),
            Passage::Parameter {to,noun,passing,..} => Claim::Passed {to:to.value,noun,passing},
            Passage::Result {to,..} => receipt(to.delivered.value),
        },
        Event::Store(r) => receipt(r),
        Event::Inspect {what,discriminant} => Claim::Reads {what,discriminant},
        Event::Change {what,noun,through:None} => Claim::Changes {what,noun},
        Event::Change {what,noun,through:Some(through)} => Claim::ChangesThrough {what,noun,through},
        Event::End {cause,loan} => ends(cause,loan),
        Event::Leaves {what,..} => Claim::OutOfScope {what},
        Event::Destruction(d) => match d {
            Destruction::Old {of,noun,frequency} | Destruction::Part {of,noun,frequency,named:true} =>
                Claim::OldDropped {of,noun,conditional:matches!(frequency,Frequency::Conditional(_))},
            Destruction::Part {noun,frequency:Frequency::Always,..} => Claim::ItsDropped {noun:noun.into()},
            Destruction::Part {noun,frequency:Frequency::Conditional(_),..} => Claim::DroppedIfThere {noun},
        },
        Event::Address {pointer,target} => Claim::RawPointer {what:pointer,to:target},
        Event::UntilDrop {loan,holder,line} => Claim::UntilDrop {loan,holder,line},
    }
}

fn say<A:Clone>(fact:&Fact<A>) -> Option<Sentence> {
    let claim=match fact {
        Fact::Event {what,when,..} =>
            return Some(Sentence {when:*when,may:fact.possible(),claim:event(what.clone())}),
        Fact::State(Stretch::Here(s)) => state(s),
        Fact::State(Stretch::Elsewhere) => Claim::OtherPathBeside,
        Fact::State(Stretch::Inside{..}) => return None,
        Fact::Rule(r) => match r.clone() {
            Rule::Body(what) => Claim::Body(what),
            Rule::Capture {by,place,mode} => Claim::Capture {by,place,mode},
            Rule::PassingMutable {what,binding} => Claim::PassingMutable {what,binding},
            Rule::Assigning {what,noun,copies,binding} => Claim::Assigning {what,noun,copies,binding},
            Rule::Immutable {what} => Claim::NotMut {what},
            Rule::Declaration {what,rule} => Claim::Declared {what,rule},
            Rule::Signature {of,result,inputs} => Claim::Signature {of,result,inputs},
            Rule::Lifetime {what,lifetime} => Claim::Lifetime {what,lifetime},
        },
    };
    Some(claim.into())
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(transparent)]
pub struct Caption(Vec<Explanation>);

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
struct Explanation {
    #[serde(flatten)]
    sentence:Sentence,
    /// Positions in the input stream. They stay meaningful when
    /// equal claims have been collected into one explanation.
    #[serde(skip)]
    inputs:Vec<usize>,
    #[serde(skip)]
    consequence:bool,
    /// Further evidence for the same sentence. The receiver, names or
    /// loan ids can be different without changing what the reader sees.
    #[serde(skip_serializing_if="Vec::is_empty")]
    also:Vec<Claim>,
}
/// A claim and its immediate consequence. The words layer never
/// needs to know how its input positions map to source code.
#[derive(Debug,PartialEq,Eq)]
pub struct Bullet {
    pub heading:Option<&'static str>,
    pub text:String,
    pub inputs:Vec<usize>,
    /// Positions in the finished caption, including any consequence.
    pub sentences:Vec<usize>,
}
impl Caption {
    /// Which supplied facts each sentence used, including facts merged
    /// into the same sentence. Positions are in the original input.
    pub fn inputs(&self) -> impl Iterator<Item=&[usize]> {
        self.0.iter().map(|e|e.inputs.as_slice())
    }

    pub fn bullets(&self)->Vec<Bullet> {
        let mut result=Vec::<Bullet>::new();
        for (index,e) in self.0.iter().enumerate() {
            let heading=e.sentence.when.map(|w|w.words().trim_end_matches(", "));
            let text=crate::claim::print([&Sentence {when:None,..e.sentence.clone()}]);
            if e.consequence {
                if let Some(prior)=result.iter_mut().rev().find(|b| b.heading==heading &&
                    b.inputs.iter().any(|i|e.inputs.contains(i))) {
                    prior.text.push(' ');
                    prior.text.push_str(&text);
                    prior.sentences.push(index);
                    // Each earlier prerequisite already has a bullet
                    // with its own piece. Do not attribute the last
                    // release to any of those earlier pieces.
                    continue;
                }
            }
            result.push(Bullet {heading,text,inputs:e.inputs.clone(),sentences:vec![index]});
        }
        result
    }

    pub fn words(&self) -> String { crate::claim::print(self.0.iter().map(|s|&s.sentence)) }
    pub fn wordings(&self) -> impl Iterator<Item=Wording> + '_ {self.0.iter().map(|s|s.sentence.claim.wording(s.sentence.may))}
    pub fn is_empty(&self) -> bool {self.0.is_empty()}
    pub fn len(&self) -> usize {self.0.len()}

    /// Loan ids told by more than one `BorrowMade` sentence for the same
    /// subject under the same condition (`when`).
    /// (Distinct subjects from `Loan::with_others`, e.g. `what h.left points to`
    /// and `what h.right points to`, intentionally have one sentence per subject.)
    pub fn duplicate_loan_starts(&self) -> Vec<usize> {
        let mut seen = std::collections::BTreeSet::new();
        let mut dups = Vec::new();
        for e in &self.0 {
            if let Claim::BorrowMade { loan, .. } = &e.sentence.claim {
                if let Some(id) = loan.number() {
                    if !seen.insert((e.sentence.when, id, loan.what().text.as_str()))
                        && !dups.contains(&id)
                    {
                        dups.push(id);
                    }
                }
            }
        }
        dups
    }
}

/// A fixed introduction stands once before the facts to which it applies.
/// Simultaneous endings with one last holder form a single list.
pub fn caption<'a,A:Clone+'a>(facts:impl IntoIterator<Item=&'a Fact<A>>) -> Caption {
    with_limits(facts.into_iter().map(|f|((), f, None)))
}

/// One introduction can cover more than one event. A limit belongs
/// immediately after its end. Another event on the very same line
/// can already end that second loan.
fn subjects(mut sentence: Sentence)->impl Iterator<Item=Sentence> {
    fn loan_of(s:&mut Sentence)->Option<&mut Loan> {
        match &mut s.claim {
            Claim::Borrowed {loan,..}|Claim::BorrowMade {loan,..}|Claim::UntilDrop {loan,..}=>Some(loan),
            _=>None,
        }
    }
    let others=loan_of(&mut sentence).map(|l|std::mem::take(&mut l.also)).unwrap_or_default();
    let rest=(!others.is_empty()).then(||sentence.clone());
    std::iter::once(sentence).chain(others.into_iter().map(move |name| {
        let mut next=rest.as_ref().unwrap().clone();
        loan_of(&mut next).unwrap().what=name;
        next
    }))
}

/// Two exits from a scope can share a mark. They can share a bullet
/// only when they agree about what happened to the value as well.
struct Statement {
    first: Explanation,
    outcome: Option<Explanation>,
}
impl Statement {
    fn same_wording(&self, other:&Self) -> bool {
        self.first.consequence == other.first.consequence &&
        self.first.sentence.same_wording(&other.first.sentence) &&
        match (&self.outcome,&other.outcome) {
            (None,None)=>true,
            (Some(a),Some(b))=>a.sentence.same_wording(&b.sentence),
            _=>false,
        }
    }

    /// On separate expressions the same words can refer to
    /// different loans. Keep each end with its own loan.
    fn same_claims(&self, other: &Self) -> bool {
        let same = |a: &Explanation, b: &Explanation| {
            a.consequence == b.consequence && a.sentence == b.sentence && a.also == b.also
        };
        same(&self.first, &other.first) &&
            match (&self.outcome, &other.outcome) {
                (None, None) => true,
                (Some(a), Some(b)) => same(a,b),
                _ => false,
            }
    }

    /// Consecutive uses of the same place can point at several
    /// operands. Keep each loan id in the explanation. A change of
    /// value or a release must keep its own position.
    fn repeated_use(&self,other:&Self)->bool {
        let a=&self.first.sentence;
        let b=&other.first.sentence;
        if a.when!=b.when || a.may!=b.may {return false}
        let same=|c:&Claim|match (&a.claim,c) {
            (Claim::Reads{..}|Claim::CopiedTo{..}|Claim::CopiedIntoNew{..},_)=>a.claim==*c,
            (Claim::BorrowMade{loan:x,by,then,reborrow},
             Claim::BorrowMade{loan:y,by:r,then:t,reborrow:q})=>
                x.what()==y.what() && x.how()==y.how() && by==r && then==t && reborrow==q,
            _=>false,
        };
        same(&b.claim) && self.first.also.iter().chain(&other.first.also).all(same)
    }

    fn merge(&mut self, other:Self) {
        self.first.merge(other.first);
        if let (Some(a),Some(b))=(&mut self.outcome,other.outcome) { a.merge(b); }
    }
}

impl Sentence {
    /// Does this tell the same end of the same loans?
    fn ends_too(&self,other:&Self)->bool {
        let (Claim::BorrowEnds {cause:a,loans:told},Claim::BorrowEnds {cause:b,loans})=(&self.claim,&other.claim) else {return false};
        self.when==other.when && a==b && loans.iter().all(|l|told.iter().any(|k|k==l))
    }
}

#[derive(Default)]
struct Group {
    facts:Vec<Statement>,
}
impl Explanation {
    fn of(sentence:Sentence,index:usize,consequence:bool)->Self {
        Self {sentence,inputs:vec![index],consequence,also:vec![]}
    }

    fn include(&mut self,index:usize) {
        if !self.inputs.contains(&index) {self.inputs.push(index);}
    }

    fn merge(&mut self,other:Self) {
        for i in other.inputs {self.include(i);}
        for claim in std::iter::once(other.sentence.claim).chain(other.also) {
            if self.sentence.claim != claim && !self.also.contains(&claim) {
                self.also.push(claim);
            }
        }
    }
}
impl Group {
    fn ends(&self,sentence:&Sentence)->bool {
        self.facts.iter().any(|s|s.first.sentence.ends_too(sentence))
    }

    fn record(&mut self,sentence:Sentence,index:usize) {
        if let Claim::BorrowEnds {cause,loans}=&sentence.claim {
            for item in &mut self.facts {
                let s=&mut item.first.sentence;
                let Claim::BorrowEnds {cause:k,loans:to}=&mut s.claim else {continue};
                if s.may!=sentence.may || k!=cause || to.how()!=loans.how() {continue;}
                if s.may && to.names()!=loans.names() {continue;}
                for loan in loans.iter() { to.push(loan.clone()); }
                item.first.include(index);
                return;
            }
        }
        if let Some(item)=self.facts.iter_mut().find(|e|e.outcome.is_none() && e.first.sentence==sentence) {
            item.first.include(index);
            return;
        }
        self.facts.push(Statement { first:Explanation::of(sentence,index,false), outcome:None });
    }

    fn add(&mut self,sentence:Sentence,index:usize) {
        for s in subjects(sentence) {self.record(s,index);}
    }
}

/// The restriction on the following gap is a consequence of every
/// release which supplies it, including those on different pieces.
#[derive(Default)]
struct Following(Vec<Explanation>);

impl Following {
    fn add(&mut self,limit:&Lending,index:usize) {
        for next in subjects(Sentence::from(borrowed(limit.clone()))) {
            if let Some(e)=self.0.iter_mut().find(|e|e.sentence==next) {
                e.include(index);
            } else {self.0.push(Explanation::of(next,index,true));}
        }
    }

    fn caption(self,ordered:Vec<(usize,Statement)>)->Caption {
        // First complete the evidence for each occurrence across its
        // alternatives. Then collect successive uses in that order.
        let mut order=Vec::<Statement>::with_capacity(ordered.len());
        for (_,s) in ordered {
            if let Some(last)=order.last_mut().filter(|p|p.repeated_use(&s)) {
                last.merge(s);
            } else {
                order.push(s);
            }
        }
        if !self.0.is_empty() {
            // Each input has a known position after grouping. A release
            // that names several places finishes at its last subject.
            let mut position=std::collections::BTreeMap::new();
            for (i,s) in order.iter().enumerate() {
                for &input in &s.first.inputs {position.insert(input,i);}
            }
            let mut after=self.0.into_iter().map(|e|{
                let last=e.inputs.iter().map(|key|position[key]).max().unwrap();
                (last,e)
            }).collect::<Vec<_>>();
            after.sort_by_key(|&(last,_)|last);
            for (last,first) in after.into_iter().rev() {
                order.insert(last+1,Statement {first,outcome:None});
            }
        }
        Caption(order.into_iter().flat_map(|s|std::iter::once(s.first).chain(s.outcome)).collect())
    }
}

fn outcome<A>(fact:&Fact<A>) -> Option<Sentence> {
    if let Fact::Event {what:Event::Transfer(Passage::Lend {
        duration:Duration::Borrow {then,shared:Some(loan),..},to,..
    }),when,may}=fact {
        let claim=Claim::BorrowMade {by:to.delivered.value.clone(),loan:loan.clone(),then:then.clone(),reborrow:true};
        return Some(Sentence {when:*when,may:may.possible(),claim})
    }
    let Fact::Event {what:Event::Leaves {noun,part,then,..},when,may}=fact else {return None};
    let claim=match then {
        ScopeDrop::None|ScopeDrop::Partial{..}=>return None,
        ScopeDrop::Dropped {noun}=>Claim::ItsDropped {noun:noun.clone()},
        ScopeDrop::IfPresent(_)=>Claim::DroppedIfThere {noun:noun.clone()},
        ScopeDrop::Moved {lines}=>match part {
            Some(what)=>Claim::PartMoved {what:what.clone(),lines:lines.as_slice().to_vec()},
            None=>Claim::ItMovedOut {noun:noun.clone(),lines:lines.as_slice().to_vec()},
        },
    };
    Some(Sentence {when:*when,may:may.possible(),claim})
}

/// The input order is the order of the pieces supplied by the
/// drawing. Only simultaneous ends can share a list of lenders.
/// The same claim on several pieces still has just one bullet.
pub fn with_limits<'a, A: Clone + 'a, P: Eq>(
    facts: impl Iterator<Item=(P, &'a Fact<A>, Option<&'a Lending>)>
) -> Caption {
    with_steps(facts.map(|(piece,fact,limit)|(piece,fact,limit,0)))
}

/// The drawing distinguishes successive occurrences of one action
/// from alternative witnesses of it. Only witnesses of the same
/// occurrence can share a sentence.
pub fn with_steps<'a, A: Clone + 'a, P: Eq>(
    facts: impl Iterator<Item=(P, &'a Fact<A>, Option<&'a Lending>,usize)>
) -> Caption {
    let mut groups = Vec::<(P, usize, Group)>::new();
    let mut following=Following::default();
    // A loan ends once on a row, whatever pieces of it take part.
    let facts = facts.enumerate().filter_map(|(i,(piece,fact,limit,n))|Some((i,piece,fact,limit,n,say(fact)?)));
    for (index, piece, fact, limit, n, sentence) in facts {
        let told = groups.iter().position(|(_,_,g)|g.ends(&sentence));
        if told.is_none() && groups.last().is_none_or(|(at,step,g)| *at != piece || *step != n ||
            g.facts[0].first.sentence.when != sentence.when) {
            groups.push((piece, n, Group::default()));
        }
        let at = told.unwrap_or(groups.len()-1);
        let group = &mut groups[at].2;
        if let Some(then)=outcome(fact) {
            group.facts.push(Statement {
                first:Explanation::of(sentence,index,false),
                outcome:Some(Explanation::of(then,index,true)),
            });
        } else {
            group.add(sentence,index);
            if let Some(limit)=limit {following.add(limit,index);}
            if let Fact::State(Stretch::Here(State::Moved{also,may,whole,until_new,..}))=fact {
                for parts in also {
                    group.add(parts.claim(*may,whole.clone(),*until_new).into(),index);
                }
            }
        }
    }
    let mut ordered = Vec::<(usize,Statement)>::new();
    for (_, n, group) in groups {
        let mut here = Vec::<Statement>::new();
        for item in group.facts {
            if let Some(s) = here.iter_mut().find(|s| s.same_wording(&item)) {
                s.merge(item);
            } else {
                here.push(item);
            }
        }
        for item in here {
            // Alternative ends with a shared continuing restriction
            // are one statement. Distinct issues of a loan can have
            // the same words but an intervening action separates them.
            let last=ordered.len();
            if let Some((_,(_,s))) = ordered.iter_mut().enumerate().find(|(i,(step,s))|
                *step==n && (s.same_claims(&item) || (*i+1==last && item.first.sentence.may
                    && s.same_wording(&item)))) {
                s.merge(item);
            } else {
                ordered.push((n,item));
            }
        }
    }
    following.caption(ordered)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn check(p:Passage<usize>,expected:&str) {
        assert_eq!(p.ends(),(&7,&11));
        let fact=Fact::Event {what:Event::Transfer(p),when:None,may:Certainty::Certain};
        assert_eq!(caption([&fact]).words(),expected);
    }
    #[test]
    fn a_common_restriction_retains_the_identity_of_each_loan() {
        let state = |number, name:&str, how, by:&str, may| Stretch::Here(State::Lent(Lending {
            loan:Loan::record(name.into(),how,Some(number)), by:NonEmpty::one(Keeper(by.into())), may, line:None, indirect:false,
        }));
        let first = state(3,"s",How::Shared,"r",Certainty::Certain);
        let next = state(7,"s",How::Shared,"r",Certainty::Certain);
        assert!(first.same_claim(&next));
        let fork = Fork {kind:ForkKind::If, source:[1,2], at:3, along:[4,5], entering:false, failure_only:false};
        let sometimes = |at| state(3,"s",How::Shared,"r",Certainty::Possible(Fork {at,..fork}));
        assert!(sometimes(4).same_claim(&sometimes(8)));
        for different in [
            sometimes(5),
            state(7,"s",How::Mutable,"r",Certainty::Certain),
            state(7,"t",How::Shared,"r",Certainty::Certain),
            state(7,"s",How::Shared,"other",Certainty::Certain),
            Stretch::Elsewhere, Stretch::Inside {above:1, below:2},
        ] {
            assert!(!first.same_claim(&different),"{different:?}");
        }
        let facts=[Fact::<()>::State(first), Fact::State(next)];
        let text=caption(&facts);
        assert_eq!(text.len(),1);
        assert_eq!(text.bullets()[0].inputs,[0,1]);
        let record=serde_json::to_value(&text).unwrap();
        assert_eq!(record[0]["claim"]["Borrowed"]["loan"],3);
        assert_eq!(record[0]["also"][0]["Borrowed"]["loan"],7);
    }

    #[test]
    fn movement_and_caption_have_the_same_two_ends() {
        check(Passage::Give {from:Located::new(7,"s".into()),to:crate::Arrival::new(11,To::Place("t".into())),method:Method::Move},"s moves into t.");
        check(Passage::Parameter {from:7,passing:Passing::Move,to:Located::new(11,"s".into()),noun:crate::TypeName::of(crate::TypeForm::Rust("String".parse().unwrap()))},"The caller moves a String into s.");
        check(Passage::Result {from:7,to:crate::Arrival::new(11,Receipt::Into {what:"s".into(),supply:Assignment::Value,noun:crate::TypeName::of(crate::TypeForm::Rust("String".parse().unwrap()))}),method:Method::Move},"s is assigned a String.");
        check(Passage::Result {from:7,to:crate::Arrival::new(11,Receipt::Into {
            what:Name::new_value(&Some(crate::TypeName::of(crate::TypeForm::Array))),
            noun:crate::TypeName::of(crate::TypeForm::Rust("String".parse().unwrap())),
            supply:Assignment::Produced(Callee::written("String::from",0..12).unwrap()),
        }),method:Method::Move},"String::from moves a String into the new array.");
    }
    #[test]
    fn two_loans_of_one_place_have_two_identities_and_one_subject() {
        for may in [false,true] {
            let end = |id| Fact::<()>::Event {
                what: Event::End {
                    cause: Some(if may { EndCause::Sometimes(Some(Fork {
                        kind:ForkKind::If,source:[1,7],at:id,along:[1,2],entering:false,failure_only:false
                    })) } else {EndCause::Every}),
                    loan: Loan::record("q".into(),How::Shared,Some(id)),
                },
                when:None, may:Certainty::Certain,
            };
            let c = caption([&end(3), &end(7), &end(3)]);
            let verb = if may { "may end" } else { "ends" };
            assert_eq!(c.words(),format!("The immutable borrow of q {verb} here."));
            let wire = serde_json::to_value(c).unwrap();
            let claim = &wire[0]["claim"]["BorrowEnds"];
            assert_eq!(claim["loans"],serde_json::json!([3,7]));
            assert_eq!(claim["of"].as_array().unwrap().len(),1);
        }
    }
    #[test]
    fn endings_with_distinct_subjects_share_a_list_only_on_their_own_piece() {
        let end = |name: &str| Fact::<()>::Event {
            what: Event::End {
                cause: Some(EndCause::Every), loan: Loan::of_a_test(name, How::Shared),
            },
            when: None,
            may: Certainty::Certain,
        };
        let (x, y) = (end("x"), end("y"));
        let separate = with_limits([(1,&x,None), (2,&y,None), (3,&x,None)].into_iter());
        assert_eq!(separate.words(), "The immutable borrow of x ends here. The immutable borrow of y ends here.");
        let bullets = separate.bullets();
        assert_eq!(bullets[0].inputs, [0,2]);
        assert_eq!(bullets[1].inputs, [1]);
        let together = with_limits([(1,&x,None), (1,&y,None)].into_iter());
        assert_eq!(together.words(), "The immutable borrow of x and y ends here.");
    }
    #[test]
    fn two_separate_issues_of_a_loan_name_their_own_ends() {
        let lend = |n| Loan::record("s".into(), How::Shared, Some(n));
        let end = |n| Fact::<()>::Event {
            what: Event::End { cause: Some(EndCause::Every), loan: lend(n) },
            when: None, may: Certainty::Certain,
        };
        let (x, y) = (end(3), end(7));
        let captions = with_limits([(1, &x, None), (2, &y, None)].into_iter());
        let bullets = captions.bullets();
        assert_eq!(bullets.len(), 2);
        assert_eq!(bullets[0].inputs, [0]);
        assert_eq!(bullets[1].inputs, [1]);
    }

    #[test]
    fn two_passes_of_one_variable_preserve_each_loan_on_one_sentence() {
        let lend = |id| Fact::Event {
            what: Event::Transfer(Passage::Lend {
                from:Located::new((), Loan::record("s".into(),How::Shared,Some(id))),
                to:crate::Arrival::new((),By::Call(Callee::indirect())),
                also:vec![],
                duration:Duration::Borrow{then:Then::OnlyHere,reborrow:false,shared:None},
            }),when:None,may:Certainty::Certain,
        };
        let c=caption([&lend(1),&lend(3),&lend(3)]);
        assert_eq!(c.words(),"The call borrows s immutably until it returns.");
        assert_eq!(c.len(),1);
        let wire=serde_json::to_value(c).unwrap();
        assert_eq!(wire[0]["claim"]["BorrowMade"]["loan"],1);
        assert_eq!(wire[0]["also"][0]["BorrowMade"]["loan"],3);
        assert_eq!(wire[0]["also"].as_array().unwrap().len(),1);

        let uses=[lend(1),lend(3),lend(4),lend(5)];
        let c=with_steps(uses.iter().enumerate().map(|(i,r)|(i,r,None,i%2)));
        // Occurrences 1 and 2 on either path each have two witnesses.
        assert_eq!(c.len(),1);
        assert_eq!(c.bullets()[0].inputs,[0,1,2,3]);
        assert_eq!(serde_json::to_value(c).unwrap()[0]["also"].as_array().unwrap().len(),3);
    }
    #[test]
    fn one_line_one_state_without_a_condition() {
        let here=Fact::<()>::State(Stretch::Here(State::Empty {what:"s".into(),may:Certainty::Certain}));
        let away=Fact::<()>::State(Stretch::Elsewhere);
        assert_eq!(caption([&here]).words(),"s has no value yet.");
        assert_eq!(caption([&away]).words(),"The code beside this belongs to another path.");
        assert!(NonEmpty::<Name>::collect([]).is_none());
    }
}
