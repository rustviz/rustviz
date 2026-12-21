//! V1 uses rustc debug notation. Consume it in full, including edge
//! endpoints, exclusions and the observation order used in evidence.
use super::Loc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Before,
    At,
    AfterNormal,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cut {
    pub at: Loc,
    pub phase: Phase,
    pub via: Option<Loc>,
}
impl Cut {
    pub fn label(self) -> String {
        format!("{:?}(bb{}[{}])", self.phase, self.at.0, self.at.1)
    }
}
#[derive(Debug)]
pub(super) struct Obs {
    pub start: Cut,
    pub stops: Vec<Cut>,
    pub avoid: Vec<Cut>,
    pub arms: Vec<Vec<(Loc, Loc, bool)>>,
    pub drawn: bool,
}

struct Parser<'a>(&'a str);
impl Parser<'_> {
    fn take(&mut self, s: &str) -> Option<()> {
        self.0 = self.0.strip_prefix(s)?;
        Some(())
    }
    fn number(&mut self) -> Option<u32> {
        let (n, r) = self.0.split_at(self.0.find(|c: char| !c.is_ascii_digit())?);
        self.0 = r;
        n.parse().ok()
    }
    fn loc(&mut self) -> Option<Loc> {
        self.take("bb")?;
        let bb = self.number()?;
        self.take("[")?;
        let i = self.number()?;
        self.take("]")?;
        Some((bb, i))
    }
    fn edge(&mut self) -> Option<Cut> {
        let from = self.loc()?;
        self.take(", ")?;
        Some(Cut {
            at: self.loc()?,
            via: Some(from),
            phase: Phase::Before,
        })
    }
    fn cut(&mut self) -> Option<Cut> {
        let c = if self.take("OnEdge(").is_some() {
            self.edge()?
        } else {
            let phase = if self.take("At(").is_some() {
                Phase::At
            } else if self.take("Before(").is_some() {
                Phase::Before
            } else {
                self.take("AfterNormal(")?;
                Phase::AfterNormal
            };
            Cut {
                at: self.loc()?,
                via: None,
                phase,
            }
        };
        self.take(")")?;
        Some(c)
    }
    fn list<T>(&mut self, mut read: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        self.take("[")?;
        let mut v = vec![];
        if self.take("]").is_none() {
            loop {
                v.push(read(self)?);
                if self.take("]").is_some() {
                    break;
                }
                self.take(", ")?;
            }
        }
        Some(v)
    }
    fn obs(&mut self, depth: u32) -> Option<Vec<Obs>> {
        if depth > 16 {
            return None;
        }
        if self.take("Union(").is_some() {
            let xs = self.list(|p| p.obs(depth + 1))?;
            self.take(")")?;
            return Some(xs.into_iter().flatten().collect());
        }
        let mut stops = vec![];
        let mut avoid = vec![];
        let mut arms = vec![];
        let mut drawn = false;
        let starts = if self.take("Point(").is_some() {
            let c = self.cut()?;
            self.take(")")?;
            vec![c]
        } else if self.take("Edge(").is_some() {
            let c = self.edge()?;
            self.take(")")?;
            vec![c]
        } else {
            drawn = self.take("DrawnSpan").is_some();
            let lane = !drawn && self.take("LaneSpan").is_some();
            if !drawn && !lane {
                self.take("Span")?;
            }
            self.take(" { from: ")?;
            let starts = if lane || drawn {
                vec![self.cut()?]
            } else {
                self.list(Self::cut)?
            };
            self.take(", to: ")?;
            stops = if lane { vec![self.cut()?] } else { self.list(Self::cut)? };
            if lane || drawn {
                self.take(", avoid: ")?;
                avoid = self.list(Self::cut)?;
            }
            if drawn {
                self.take(", arms: ")?;
                arms = self.list(|p| {
                    p.list(|p| {
                        p.take("(")?;
                        let edge = p.edge()?;
                        p.take(", ")?;
                        let selected = if p.take("true").is_some() {
                            true
                        } else {
                            p.take("false")?;
                            false
                        };
                        p.take(")")?;
                        Some((edge.via?, edge.at, selected))
                    })
                })?;
            }
            self.take(" }")?;
            starts
        };
        Some(
            starts
                .into_iter()
                .map(|start| Obs {
                    start,
                    stops: stops.clone(),
                    avoid: avoid.clone(),
                    arms: arms.clone(),
                    drawn,
                })
                .collect(),
        )
    }
}
pub(super) fn parse(s: &str) -> Option<Vec<Obs>> {
    let mut p = Parser(s);
    let obs = p.obs(0)?;
    p.0.is_empty().then_some(obs)
}
pub(super) fn loc(s: &str) -> Option<Loc> {
    let mut p = Parser(s);
    let l = p.loc()?;
    p.0.is_empty().then_some(l)
}

pub(super) fn mark(s: &str, site: &str) -> bool {
    let mut p = Parser(s);
    let mut parse = || {
        match site {
            "operand" => {
                p.take("Operand(")?;
                p.loc()?;
                p.take(")")?;
            }
            "stroke" => {
                p.take("Stroke { lane: LaneId(")?;
                p.number()?;
                p.take("), from: SiteId(")?;
                p.number()?;
                p.take("), to: SiteId(")?;
                p.number()?;
                p.take(") }")?;
            }
            "dot" => {
                if p.take("DotEffect(SiteId(").is_none() && p.take("DotInput(SiteId(").is_none() {
                    p.take("DotOutput(SiteId(")?;
                }
                p.number()?;
                p.take("))")?;
            }
            "arrow" => {
                p.take("Arrow(ArrowId(")?;
                p.number()?;
                p.take("))")?;
            }
            _ => return None,
        }
        Some(p.0.is_empty())
    };
    parse() == Some(true)
}
