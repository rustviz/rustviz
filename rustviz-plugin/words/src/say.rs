//! Total projection from facts to the closed list of sentences.
//! Captions and the wire claims they contain cannot be built by a caller.
use crate::claim::{Claim, Sentence};
use super::*;

fn borrowed(Lending {loan,by,may,line}:Lending) -> Claim {
    Claim::Borrowed {loan,by:by.as_slice().to_vec(),may:may.possible(),line}
}

fn state(s:&State) -> Claim {
    match s.clone() {
        State::Held {what,owns,noun} => Claim::Holds {what,owns,noun},
        State::Reference {what,how,to} => Claim::IsReference {what,how,to},
        State::Carrier {what,owns,noun,borrows} => Claim::IsBorrowing {what,owns,noun,borrows:borrows.as_slice().to_vec()},
        State::Empty {what,may} => Claim::NoValue {what,may:may.possible()},
        State::Moved {what,lines,may,whole,until_new} => Claim::MovedOut {
            what:what.as_slice().to_vec(),lines:lines.as_slice().to_vec(),may:may.possible(),whole,until_new,
        },
        State::Lent(reason) => borrowed(reason),
        State::Reserved {by,loan} => Claim::Reserved {by,loan},
        State::Guard {what} => Claim::Guard {what},
    }
}

fn receipt(r:Receipt) -> Claim {
    match r {
        Receipt::Moved {from,what} => Claim::Moves {what:from,to:To::Place(what)},
        Receipt::Borrow {what,loan,reborrow} => Claim::BorrowMade {
            by:By::Holder(Keeper(what)),loan,then:Then::Made,reborrow
        },
        Receipt::Into {what,noun,supply} => Claim::GetsNew {what,noun,supply},
        Receipt::Caller {noun,producer} => Claim::CallerGetsThis {noun,producer},
        Receipt::Temporary {of,noun} => Claim::ResultIsTemporary {of,noun},
    }
}
fn event<A>(e:Event<A>) -> Claim {
    match e {
        Event::Transfer(transfer) => match transfer {
            Passage::Give {from,to,method:Method::Move} => Claim::Moves {what:from.value,to:to.value},
            Passage::Give {from,to,method:Method::Copy} => match to.value {
                To::Caller => Claim::CopiedTo {what:from.value,to:"the caller".into(),into:false,caller:true},
                To::Place(to) => Claim::CopiedTo {what:from.value,to,into:false,caller:false},
                To::Into(f) => Claim::CopiedTo {what:from.value,to:f.into(),into:true,caller:false},
                To::Capture(kind) => Claim::CopiedTo {what:from.value,to:kind.name(),into:true,caller:false},
                To::New {noun} => Claim::CopiedIntoNew {what:from.value,noun},
            },
            Passage::Lend {from,to,duration} => match duration {
                Duration::Borrow {then,reborrow} => Claim::BorrowMade {by:to.value,loan:from.value,then,reborrow},
                Duration::Reserved => Claim::Reserved {by:to.value,loan:from.value},
            },
            Passage::Back {from,to,branch} => Claim::BorrowEnds {last:from.value,loans:to.value.into(),branch},
            Passage::Parameter {to,noun,passing,..} => Claim::Passed {to:to.value,noun,passing},
            Passage::Result {to,..} => receipt(to.value),
        },
        Event::Store(r) => receipt(r),
        Event::Inspect {what,discriminant} => Claim::Reads {what,discriminant},
        Event::Change {what,noun,through:None} => Claim::Changes {what,noun},
        Event::Change {what,noun,through:Some(through)} => Claim::ChangesThrough {what,noun,through},
        Event::End {last,loan,branch} => Claim::BorrowEnds {last,loans:loan.into(),branch},
        Event::Leaves {what,..} => Claim::OutOfScope {what},
        Event::Destruction(d) => match d {
            Destruction::Part {noun,frequency:Frequency::Always,..} => Claim::ItsDropped {noun},
            Destruction::Part {noun,frequency:Frequency::Conditional(_),..} => Claim::DroppedIfThere {noun},
            Destruction::Old {of,noun,frequency} => Claim::OldDropped {of,noun,conditional:matches!(frequency,Frequency::Conditional(_))},
        },
        Event::Address {pointer,target} => Claim::RawPointer {what:pointer,to:target},
        Event::UntilDrop {loan,holder,line} => Claim::UntilDrop {loan,holder,line},
    }
}

fn say<A:Clone>(fact:&Fact<A>) -> Option<Sentence> {
    let claim=match fact {
        Fact::Event {what,when,may} => {
            let mut claim=event(what.clone());
            if let Claim::BorrowEnds {last,branch,..}=&mut claim {
                if may.possible() { *last=None; *branch=false; }
            }
            return Some(Sentence {when:*when,may:may.possible(),claim});
        }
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
    /// Further evidence for the same sentence. The receiver, names or
    /// loan ids can be different without changing what the reader sees.
    #[serde(skip_serializing_if="Vec::is_empty")]
    also:Vec<Claim>,
}
impl Caption {
    pub fn words(&self) -> String { crate::claim::print(self.0.iter().map(|s|&s.sentence)) }
    pub fn wordings(&self) -> impl Iterator<Item=Wording> + '_ {self.0.iter().map(|s|s.sentence.claim.wording(s.sentence.may))}
    pub fn is_empty(&self) -> bool {self.0.is_empty()}
    pub fn len(&self) -> usize {self.0.len()}
}

/// A fixed introduction stands once before the facts to which it applies.
/// Simultaneous endings with one last holder form a single list.
pub fn caption<'a,A:Clone+'a>(facts:impl IntoIterator<Item=&'a Fact<A>>) -> Caption {
    with_limits(facts.into_iter().map(|f|(f,None)))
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

#[derive(Default)]
struct Group {
    facts: Vec<Sentence>,
    limits: Vec<(usize,Sentence)>,
}
impl Group {
    fn record(&mut self,sentence:Sentence) -> usize {
        if let Claim::BorrowEnds {last,loans,branch}=&sentence.claim {
            for (i,s) in self.facts.iter_mut().enumerate() {
                let Claim::BorrowEnds {last:k,loans:to,branch:b}=&mut s.claim else {continue};
                if s.may!=sentence.may || k!=last || b!=branch || to.how()!=loans.how() {continue;}
                if s.may && to.names()!=loans.names() {continue;}
                for loan in loans.iter() {
                    to.push(loan.clone());
                }
                return i;
            }
        }
        if let Some(i)=self.facts.iter().position(|s|s==&sentence) {return i;}
        self.facts.push(sentence);
        self.facts.len()-1
    }

    fn add(&mut self,sentence:Sentence,limit:Option<&Lending>) {
        let mut i=0;
        for s in subjects(sentence) { i=self.record(s); }
        if let Some(limit)=limit {
            for next in subjects(Sentence::from(borrowed(limit.clone()))) {
            if let Some((at,_))=self.limits.iter_mut().find(|(_,s)|*s==next) {
                *at=(*at).max(i);
            } else {
                self.limits.push((i,next));
            }
            }
        }
    }

    fn ordered(mut self)->Vec<Sentence> {
        self.limits.sort_by_key(|(i,_)|*i);
        for (i,s) in self.limits.into_iter().rev() {self.facts.insert(i+1,s);}
        self.facts
    }
}

pub fn with_limits<'a,A:Clone+'a>(
    facts:impl Iterator<Item=(&'a Fact<A>,Option<&'a Lending>)>
) -> Caption {
    let mut groups:Vec<Group>=vec![];
    for (fact,limit) in facts {
        let Some(sentence)=say(fact) else {continue};
        let n=groups.iter().position(|g|g.facts[0].when==sentence.when)
            .unwrap_or_else(||{groups.push(Group::default());groups.len()-1});
        groups[n].add(sentence,limit);
        if let Fact::Event {what:Event::Leaves {noun,part,then,..},when,may}=fact {
            let claim=match then {
                ScopeDrop::None|ScopeDrop::Partial{..}=>continue,
                ScopeDrop::Dropped {noun}=>Claim::ItsDropped {noun:noun.clone()},
                ScopeDrop::IfPresent(_)=>Claim::DroppedIfThere {noun:noun.clone()},
                ScopeDrop::Moved {lines}=>match part {
                    Some(what)=>Claim::PartMoved {what:what.clone(),lines:lines.as_slice().to_vec()},
                    None=>Claim::ItMovedOut {noun:noun.clone(),lines:lines.as_slice().to_vec()},
                },
            };
            groups[n].add(Sentence {when:*when,may:may.possible(),claim},None);
        }
    }
    let mut ordered=Vec::<Explanation>::new();
    for sentence in groups.into_iter().flat_map(Group::ordered) {
        if let Some(s)=ordered.iter_mut().find(|s|s.sentence.same_wording(&sentence)) {
            if s.sentence.claim!=sentence.claim && !s.also.contains(&sentence.claim) {s.also.push(sentence.claim);}
        } else {ordered.push(Explanation{sentence,also:vec![]});}
    }
    Caption(ordered)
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
    fn movement_and_caption_have_the_same_two_ends() {
        check(Passage::Give {from:Located::new(7,"s".into()),to:Located::new(11,To::Place("t".into())),method:Method::Move},"s moves into t.");
        check(Passage::Parameter {from:7,passing:Passing::Move,to:Located::new(11,"s".into()),noun:crate::TypeName::of(crate::TypeForm::Rust("String".parse().unwrap()))},"The caller moves a String into s.");
        check(Passage::Result {from:7,to:Located::new(11,Receipt::Into {what:"s".into(),supply:Assignment::Value,noun:crate::TypeName::of(crate::TypeForm::Rust("String".parse().unwrap()))}),method:Method::Move},"s is assigned a String.");
    }
    #[test]
    fn two_loans_of_one_place_have_two_identities_and_one_subject() {
        for may in [false,true] {
            let end = |id| Fact::<()>::Event {
                what: Event::End {
                    last: None,
                    loan: Loan::record("q".into(),How::Shared,Some(id)),
                    branch: false,
                },
                when:None, may:if may { Certainty::Possible(Fork {
                    kind:ForkKind::If,source:[1,7],at:0,along:[1,2],entering:false,failure_only:false
                }) } else {Certainty::Certain},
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
    fn two_passes_of_one_variable_preserve_each_loan_on_one_sentence() {
        let lend = |id| Fact::Event {
            what: Event::Transfer(Passage::Lend {
                from:Located::new((), Loan::record("s".into(),How::Shared,Some(id))),
                to:Located::new((),By::Call(Callee::indirect())),
                duration:Duration::Borrow{then:Then::OnlyHere,reborrow:false},
            }),when:None,may:Certainty::Certain,
        };
        let c=caption([&lend(1),&lend(3),&lend(3)]);
        assert_eq!(c.words(),"The call borrows s immutably until it returns.");
        assert_eq!(c.len(),1);
        let wire=serde_json::to_value(c).unwrap();
        assert_eq!(wire[0]["claim"]["BorrowMade"]["loan"],1);
        assert_eq!(wire[0]["also"][0]["BorrowMade"]["loan"],3);
        assert_eq!(wire[0]["also"].as_array().unwrap().len(),1);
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
