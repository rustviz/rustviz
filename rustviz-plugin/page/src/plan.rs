//! The evidence for a body and its projection to rows. An identifier
//! stays local to one body, even when two bodies use the same name.
use crate::graph_lines::lines as l;
use rustviz_words::{Caption, Fact, Lending, Stretch};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub type Point = usize;
pub type Way = usize;

pub type Slot = usize;

/// Source extent of an inline body, before panel rows are numbered.
#[derive(Clone, Debug, Serialize)]
pub struct Frame {
    pub mark:Mark,
    pub first: usize,
    pub last: usize,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct GapId(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Input {
    pub at: Point,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum At {
    Before(Point),
    Along(Way),
    /// A proper subset of the analysis predecessors of a join.
    Entering(GapId, Point),
}
impl At {
    pub fn way(self) -> Option<Way> {
        match self {
            Self::Along(e) => Some(e),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Key {
    Closure,
    Capture(usize,usize),
    Strand {
        slot: Slot,
        above: usize,
        below: usize,
    },
    Entry(Slot),
    Header(Slot),
    Line(Slot, At),
    Access(Input),
    /// A write of the owner initializes this component too.
    Field(Point,Slot),
    OffGraph(usize, usize),
    Issue(usize),
    End(usize),
    Drop(Point),
    Cleanup(usize),
    Member(usize),
    FieldEnd(usize),
    Saved(usize),
    Scope(Point, Slot),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Tip {
    Column(Slot, Point),
    Call(Point),
    Expression,
    Caller,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum What {
    Move,
    Copy,
    Lend { mutable: bool },
    Back { mutable: bool },
}

/// Byte range in the compiler's normalized input file. Rendering
/// maps it through the same source lines as the code panel.
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Serialize)]
pub struct Piece(pub usize,pub usize);

#[derive(Clone,Debug,PartialEq,Eq,Serialize)]
pub struct Sign {
    pub name:String,
    pub token:Option<Piece>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Evidence {
    pub piece:Option<Piece>,
    /// The transfer occurs on the edge into this written alternative.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub entering: bool,
    /// The exact rows justified by this compiler position, even
    /// when one visible stretch crosses several statement boundaries.
    #[serde(skip_serializing_if="Option::is_none")]
    pub interval:Option<(crate::rows::ModelRow,crate::rows::ModelRow)>,
    #[serde(skip_serializing_if="Option::is_none")]
    pub sign:Option<Sign>,
    pub fact: Key,
    pub at: Point,
    pub way: Option<Way>,
    pub arms: Vec<usize>,
    pub row: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jump: Option<Point>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reason {
    pub site: Evidence,
    pub data: Fact<Tip>,
}
impl Serialize for Reason {
    fn serialize<S:serde::Serializer>(&self,s:S)->Result<S::Ok,S::Error> {
        #[derive(Serialize)]
        struct Record<'a> {
            #[serde(flatten)] site:&'a Evidence,
            data:&'a Fact<Tip>,
            #[serde(skip_serializing_if="Vec::is_empty")]
            forks:Vec<rustviz_words::Fork>,
        }
        Record {site:&self.site,data:&self.data,forks:self.data.forks().collect()}.serialize(s)
    }
}
impl std::ops::Deref for Reason {
    type Target = Evidence;
    fn deref(&self) -> &Evidence {
        &self.site
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Omission {
    /// No column of its own and no conditional sentence for a
    /// part on its parent's dot.
    ConditionalPart,
    Desugared,
    Check,
    Temporary,
    Unwind,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Counts {
    pub by: BTreeMap<Omission, usize>,
    pub examples: BTreeMap<Omission, Key>,
}

/// The mark keeps the operation for the drawing and its witnesses.
/// These two consequences have no unqualified wording on other ways.
fn explanation(r: &Reason) -> bool {
    use rustviz_words::{Destruction, Event, Fact, Frequency};
    !matches!(
        &r.data,
        Fact::Event {
            may: rustviz_words::Certainty::Possible(_),
            what: Event::UntilDrop { .. }
                | Event::Destruction(Destruction::Old {
                    frequency: Frequency::Conditional(_),
                    ..
                }),
            ..
        }
    )
}

#[derive(Clone, Debug, Serialize)]
pub struct Section {
    pub above: usize,
    pub below: usize,
    pub line: Line,
    pub points: BTreeSet<At>,
}

/// This is the next gap's own limit. Its identity stays separate
/// from the event that ended a loan on the way to that gap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Following {
    pub slot: Slot,
    pub gaps: BTreeSet<At>,
    pub limit: Lending,
}

impl Serialize for Following {
    fn serialize<S:serde::Serializer>(&self,s:S)->Result<S::Ok,S::Error> {
        #[derive(Serialize)]
        struct Record<'a> {
            slot:Slot,
            gaps:&'a BTreeSet<At>,
            limit:&'a Lending,
            #[serde(skip_serializing_if="Option::is_none")]
            fork:Option<rustviz_words::Fork>,
        }
        Record {slot:self.slot,gaps:&self.gaps,limit:&self.limit,fork:self.limit.may.witness()}.serialize(s)
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Mark {
    pub causes: Vec<Reason>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub following: BTreeMap<usize, Following>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub omitted: BTreeSet<Key>,
    /// Explanation indices and successive occurrences in evaluation
    /// order on this dot. One occurrence can have several witnesses.
    #[serde(skip)]
    pub order: BTreeMap<(Key, Option<Point>), (usize,usize)>,
}
impl Mark {
    /// One notch for the consequence at this place. A separate
    /// departing lane has its own notch on the tick. In particular a
    /// write through a reference can drop the old referent even though
    /// the reference's *own* type has no destructor.
    pub fn drops(&self, spur:bool) -> (l::Falls,l::Falls) {
        use l::Falls;
        use rustviz_words::{Destruction,Event,Frequency,ScopeDrop};
        let mut main=Falls::Never;
        let mut exit=Falls::Never;
        for r in self.explained() {
            let Fact::Event {what,may,..}=&r.data else {continue};
            let (conditional,leaves)=match what {
                Event::Leaves {then:ScopeDrop::Dropped{..},..}=>(false,true),
                Event::Leaves {then:ScopeDrop::IfPresent(_),..}=>(true,true),
                Event::Destruction(Destruction::Part{frequency,..})=>(matches!(frequency,Frequency::Conditional(_)),true),
                Event::Destruction(Destruction::Old{frequency,..})=>(matches!(frequency,Frequency::Conditional(_)),false),
                _=>continue,
            };
            let notch=if may.possible() || conditional {Falls::Sometimes} else {Falls::Always};
            // A heading can describe an alternative. A plain jump
            // needs none, and still ends on the departing path.
            if spur && leaves && r.jump.is_some() {
                exit=exit.max(notch);
            } else {
                main=main.max(notch);
            }
        }
        (main,exit)
    }
    pub fn written<'a>(marks:impl Iterator<Item=&'a Self>) -> Vec<&'a Reason> {
        // Keep the evidence in its original order. Read independent
        // pieces left to right, and complete nested expressions from
        // inside out. Leave a scope after evaluating the exit operand.
        use rustviz_words::{Destruction, Duration, Event, Passage};
        use std::cmp::Reverse;
        let mut facts: Vec<_> = marks.flat_map(|m|m.causes.iter()
            .filter(move |r| !m.omitted.contains(&r.fact) && explanation(r))).collect();
        facts.sort_by_key(|r| {
            let Some(Piece(lo, hi)) = r.piece else { return (usize::MAX, 0, Reverse(0)) };
            let Fact::Event { what, .. } = &r.data else { return (lo, 0, Reverse(0)) };
            match what {
                // The old value precedes the write. A two-phase loan
                // is reserved at the method, before its arguments.
                Event::Destruction(Destruction::Old { .. }) => (lo, 0, Reverse(0)),
                Event::Transfer(Passage::Lend { duration: Duration::Reserved, .. }) => {
                    let method = r.sign.as_ref().and_then(|s| s.token)
                        .filter(|p| lo <= p.0 && p.1 <= hi);
                    (method.map_or(lo, |p| p.0), 0, Reverse(lo))
                }
                Event::End { .. } | Event::Transfer(Passage::Back { .. }) if r.entering =>
                    (lo, 0, Reverse(lo)),
                Event::End { .. } | Event::Transfer(Passage::Back { .. }) => (hi, 1, Reverse(lo)),
                Event::Leaves { .. } => (hi, 2, Reverse(lo)),
                Event::Destruction(Destruction::Part { named:true, .. }) => (hi, 3, Reverse(lo)),
                _ => (hi, 0, Reverse(lo)),
            }
        });
        facts
    }
    fn steps(&self) -> impl Iterator<Item=(&Reason,usize)> {
        let mut reasons=Self::written(std::iter::once(self));
        let step=|r:&Reason|self.order.get(&(r.fact,r.jump)).copied().unwrap_or_default();
        if !self.order.is_empty() {reasons.sort_by_key(|r|step(r).0);}
        reasons.into_iter().map(move |r| (r,step(r).1))
    }
    pub(crate) fn explained(&self) -> impl Iterator<Item=&Reason> {
        self.steps().map(|(r,_)|r)
    }
    pub fn text(&self) -> Caption {
        Self::together(std::iter::once(self))
    }
    pub fn together<'a>(parts: impl Iterator<Item = &'a Self>) -> Caption {
        rustviz_words::with_steps(parts.flat_map(|m| {
            m.steps().map(move |(r,n)| {
                    let limit = match r.fact {
                        Key::End(i) => m.following.get(&i).map(|f| &f.limit),
                        _ => None,
                    };
                    (r.piece, &r.data, limit,n)
                })
        }))
    }
}

/// A stretch has exactly one of the checker's states. In particular a
/// waiting lane has no claim about the value and no arm condition.
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub site: Evidence,
    pub stretch: Stretch,
}
impl Line {
    pub fn point(&self) -> At {
        let Key::Line(_, at) = self.site.fact else {
            unreachable!("line key required")
        };
        at
    }
    pub fn mark(&self) -> Mark {
        Mark {
            causes: vec![Reason {
                site: self.site.clone(),
                data: Fact::State(self.stretch.clone()),
            }],
            ..Default::default()
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Shown {
    pub slot: Slot,
    pub header: Mark,
    pub drawn: l::Drawn,
    pub lines: Vec<Vec<Line>>,
    pub strand: Vec<Section>,
    pub dots: Vec<Mark>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum End {
    Dot(usize, usize),
    Call(Point),
    Caller,
    Expression { row: usize, early: bool },
}

#[derive(Clone, Debug, Serialize)]
pub struct Arrow {
    pub from: End,
    pub to: End,
    pub what: What,
    pub at: Point,
    pub mark: Mark,
    /// One complete route per cause, in the same order. A loan
    /// ending has no chain of move or copy operands.
    pub via: Vec<Vec<Input>>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Picture {
    pub columns: Vec<Shown>,
    pub arrows: Vec<Arrow>,
    pub hidden: Counts,
    pub caller: BTreeMap<usize, Vec<l::Visit>>,
    #[serde(skip)]
    pub settled: Vec<usize>,
    #[serde(skip)]
    pub moved: BTreeMap<(Slot, Point), usize>,
}

/// A complete body. Its points are keys into its own calls and source rows.
#[derive(Serialize)]
pub struct Body {
    pub function: crate::data::FunctionStart,
    pub closing_line: usize,
    pub graph: Picture,
    pub closure_frame: Option<Frame>,
    pub calls: BTreeMap<Point, crate::data::Function>,
    pub rows: Vec<usize>,
}

#[test]
fn a_departure_has_its_own_drop_even_without_a_case_heading() {
    use l::Falls::{Always,Never};
    use rustviz_words::{Event,Name,Place,ScopeDrop,ScopedName,TypeForm,TypeName};
    let what = ScopedName::local(Name {
        text: "s".into(), var: None, place: Some(Place { local: 1, projection: vec![] }),
    }).unwrap();
    let noun = TypeName::of(TypeForm::Tuple);
    let mut m = Mark::default();
    m.causes.push(Reason {
        site: Evidence {
            piece: None, entering: false, interval: None, sign: None, fact: Key::Scope(2,1),
            at: 2, way: None, arms: vec![0], row: 3, jump: Some(1),
        },
        data: Fact::Event {
            what: Event::Leaves { what, part: None, noun: noun.clone(), then: ScopeDrop::Dropped { noun } },
            may: Default::default(), when: None,
        },
    });
    assert_eq!(m.drops(true), (Never,Always));
    assert_eq!(m.drops(false), (Always,Never));
    m.causes[0].site.jump = None;
    assert_eq!(m.drops(true), (Always,Never));
}
