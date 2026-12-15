#[path = "coverage.rs"]
mod coverage;
use super::holders::{self, Body, Loc};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use witness::Obs;

#[derive(Deserialize, Debug)]
struct Subject {
    fork: Option<u32>,
    flow: Option<Value>,
    loan: Option<u32>,
    issue: Option<String>,
    origin: Option<Value>,
    binding: u32,
    #[serde(default)]
    fields: Vec<usize>,
    antecedent: Option<String>,
}
#[derive(Deserialize, Debug)]
struct Stated {
    force: String,
    asserted: Vec<Vec<(u32, u32)>>,
}
#[derive(Deserialize, Debug)]
struct Computed {
    old: String,
    force: String,
}
#[derive(Deserialize, Debug)]
struct Evidence {
    obs: usize,
    at: String,
    incoming: Option<String>,
    local: u32,
    atoms: Vec<usize>,
}
#[derive(Deserialize, Debug)]
struct Atom {
    obs: usize,
    guards: Vec<String>,
}
#[derive(Deserialize, Debug)]
struct Support {
    atoms: Vec<Atom>,
    yes: Vec<usize>,
    no: Vec<usize>,
    maybe: Vec<usize>,
    unknown: Vec<usize>,
    cutoffs: u64,
    invalid: u64,
}
#[derive(Deserialize, Debug)]
struct Claim {
    id: String,
    body: u32,
    function: String,
    template: String,
    family: String,
    subject: Subject,
    predicate: String,
    kind: String,
    marks: Vec<String>,
    witness: String,
    view: String,
    window: String,
    completion: Option<String>,
    audit: String,
    exhausted: bool,
    segment: Option<(u32, u32, Vec<(String, u32)>)>,
    stated: Stated,
    support: Support,
    evidence: Vec<Evidence>,
    computed: Option<Computed>,
    selected: Vec<usize>,
}
#[derive(Debug)]
enum Verdict {
    Pass(String),
    Fail(String),
    Skip(&'static str),
}

fn require(ok: bool, why: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(why.into())
    }
}

impl Claim {
    // The support is an assertion to check, never the source of possible paths.
    fn validate(&self, obs: &[Obs], carrier: &str) -> Result<(), String> {
        let (family, pred, kind, window, site) = match self.template.as_str() {
            "last_use.path" | "last_use.one" | "last_use.some" => {
                ("Borrow", "Borrow(LastUse)", "EventAtMark", "At", "dot")
            }
            "borrow.type" | "borrow.caller" | "borrow.parameter" | "borrow.issue" => {
                require(
                    carrier == "dot"
                        || matches!(carrier, "arrow" | "call") && self.template == "borrow.issue",
                    "borrow carrier",
                )?;
                let pred = match self.template.as_str() {
                    "borrow.caller" => "Borrow(Caller)",
                    "borrow.type" => "Borrow(Type)",
                    "borrow.parameter" => "Borrow(Parameter)",
                    _ => "Borrow(Issue)",
                };
                ("Borrow", pred, "EventAtMark", "At", "operand")
            }
            t if t.starts_with("borrow.") => {
                let (p, kind) = match t {
                    "borrow.in_use" => ("Borrow(InUse)", "State"),
                    "borrow.other_path" => ("Borrow(OtherPath)", "State"),
                    "borrow.already_over" => ("Borrow(AlreadyOver)", "State"),
                    "borrow.received" => ("Borrow(Received)", "EventAtMark"),
                    "borrow.chain_origin" => ("Borrow(ChainOrigin)", "EventAtMark"),
                    "borrow.end" => ("Borrow(End)", "EventAtMark"),
                    "borrow.continues" => ("Borrow(Continues)", "State"),
                    "borrow.held" => ("Borrow(Held)", "State"),
                    "borrow.stops" => ("Borrow(Stops)", "EventAtMark"),
                    "borrow.origin" => ("Borrow(Origin)", "EventAtMark"),
                    "borrow.last_holder" => ("Borrow(LastHolderUse)", "EventAtMark"),
                    _ => return Err("unknown loan predicate".into()),
                };
                require(self.subject.loan.is_some(), "missing loan")?;
                if matches!(t, "borrow.in_use" | "borrow.other_path") {
                    ("Borrow", p, kind, "Throughout", "stroke")
                } else {
                    ("Borrow", p, kind, "At", if carrier == "arrow" { "arrow" } else { "dot" })
                }
            }
            "binding.declaration" | "binding.argument" | "binding.install" => {
                let (pred, kind, valid) = match self.template.as_str() {
                    "binding.declaration" => ("State(Declaration)", "State", carrier == "header"),
                    "binding.argument" => ("State(Argument)", "EventAtMark", matches!(carrier, "dot" | "arrow")),
                    _ => ("State(Install)", "EventAtMark", matches!(carrier, "dot" | "fn")),
                };
                require(valid, "binding carrier")?;
                ("State", pred, kind, "At", "operand")
            }
            "binding.last" => {
                require(carrier == "dot", "last use carrier")?;
                ("Borrow", "Borrow(LastUse)", "EventAtMark", "At", "operand")
            }
            "binding.join" => {
                require(carrier == "dot", "join carrier")?;
                ("State", "State(Join)", "State", "At", "operand")
            }
            "binding.fork" => {
                require(carrier == "dot" && self.subject.fork.is_some(), "fork carrier")?;
                ("State", "State(Fork)", "EventAtMark", "At", "operand")
            }
            "binding.consume" => {
                require(carrier == "dot", "consumption carrier")?;
                ("Transfer", "Transfer(Consume)", "EventAtMark", "At", "operand")
            }
            "binding.format" => {
                require(carrier == "dot", "format carrier")?;
                ("Transfer", "Transfer(Format)", "EventAtMark", "At", "operand")
            }
            "binding.drop" | "binding.scope" => {
                require(carrier == "dot", "drop carrier")?;
                let pred = if self.template == "binding.scope" { "Drop(ScopeEnd)" }
                    else if self.subject.fields.is_empty() { "Drop(Whole)" } else { "Drop(Field)" };
                ("Drop", pred, "EventAtMark", "At", "operand")
            }
            "binding.bracket" => ("State", "State(Bracket)", "State", "Throughout", "stroke"),
            "binding.lent" => ("State", "State(Lent)", "State", "Throughout", "stroke"),
            "binding.holds" => ("State", "State(Holds)", "State", "Throughout", "stroke"),
            "owns" => ("State", "State(Owns)", "State", "Throughout", "stroke"),
            "scope_end" => ("Drop", "Drop(ScopeEnd)", "EventAtMark", "At", "dot"),
            "init.staged" => (
                "Staging",
                "Staging(Init { staged: true })",
                "EventAtMark",
                "Throughout",
                "stroke",
            ),
            t if t.starts_with("flow.") => {
                let op = match t {
                    "flow.closure_init" => "ClosureInit",
                    "flow.prepared" => "Prepared",
                    "flow.replaced" => "Replaced",
                    "flow.derived" => "Derived",
                    "flow.passed" => "PassedByRef",
                    "flow.access" => {
                        require(carrier == "call" && self.subject.antecedent.is_some(), "call permission")?;
                        "PassedByRef"
                    }
                    "flow.moved" => "Moved",
                    "flow.copied" => "Copied",
                    "flow.stored" => "StoredInto",
                    "flow.capture" => "Captured",
                    "flow.write" => "WrittenThrough",
                    "flow.returned" => "Returned",
                    "flow.iterator" => "IteratorInput",
                    "flow.return_ref" => "ReturnedRef",
                    "flow.called" => "Called",
                    _ => return Err("unknown transfer predicate".into()),
                };
                require(
                    self.subject.flow.as_ref().is_some_and(|v| v[op].is_object())
                        && self.predicate.starts_with(&format!("Transfer({op} {{ ")),
                    "transfer subject",
                )?;
                ("Transfer", self.predicate.as_str(), "EventAtMark", "At", "operand")
            }
            "moved.unusable" => ("Transfer", "Transfer(UnusableAfterCall)", "EventAtMark", "At", "arrow"),
            "moved" => {
                let transfer = self
                    .predicate
                    .strip_prefix("Transfer(Moved(TransferId(")
                    .and_then(|s| s.strip_suffix(")))"))
                    .and_then(|s| s.parse::<u32>().ok());
                require(transfer.is_some(), "move predicate")?;
                ("Transfer", self.predicate.as_str(), "EventAtMark", "At", "arrow")
            }
            _ => return Err("unsupported v1 template".into()),
        };
        let point_stroke = site == "stroke" && !obs.is_empty() && obs.iter().all(|o| o.stops.is_empty());
        let window = if point_stroke { "At" } else { window };
        require(
            self.id
                .split_once(':')
                .is_some_and(|(b, i)| b.parse() == Ok(self.body) && i.parse::<u32>().is_ok())
                && !self.function.is_empty()
                && self.subject.binding != 0,
            "claim identity",
        )?;
        require(
            self.family == family
                && self.predicate == pred
                && self.kind == kind
                && self.window == window
                && self.view == "Runtime",
            "predicate/view/window",
        )?;
        require(
            match site {
                "stroke" if self.template == "binding.bracket" => carrier == "bracket",
                "stroke" => matches!(carrier, "line" | "branch_line"),
                "operand" if self.template == "binding.declaration" => carrier == "header",
                "operand" => matches!(carrier, "arrow" | "fn" | "call" | "dot" | "line" | "branch_line" | "note"),
                _ => site == carrier,
            },
            "wrong carrier",
        )?;
        require(self.marks.iter().all(|mark| witness::mark(mark, site)), "wrong mark")?;
        require(
            obs.iter().all(|o| {
                if site == "stroke" && !point_stroke {
                    !o.stops.is_empty()
                } else {
                    o.stops.is_empty()
                }
            }),
            "point/span mismatch",
        )?;
        require(
            self.completion
                .as_ref()
                .is_none_or(|s| self.template == "init.staged" && witness::loc(s).is_some()),
            "invalid completion",
        )?;
        require(
            matches!(self.stated.force.as_str(), "Universal" | "Conditional" | "Existential")
                && unique(&self.stated.asserted)
                && self.stated.asserted.iter().all(|leg| unique(leg)),
            "malformed scope",
        )?;
        require(
            matches!(
                self.audit.as_str(),
                "supported"
                    | "contradicted"
                    | "model_maybe"
                    | "empty_domain"
                    | "unassessed"
                    | "unresolved_mark"
                    | "unverified"
            ),
            "invalid audit class",
        )?;
        require(
            self.computed.is_none() || self.template.starts_with("last_use"),
            "computed family",
        )?;
        require(self.segment.is_none() || site == "stroke", "misplaced segment")?;
        let s = &self.support;
        require(
            !s.atoms.is_empty()
                || self.selected.is_empty()
                    && matches!(self.audit.as_str(), "empty_domain" | "unassessed" | "unresolved_mark"),
            "missing partition",
        )?;
        let mut buckets: Vec<_> = s
            .yes
            .iter()
            .chain(&s.no)
            .chain(&s.unknown)
            .chain(&s.maybe)
            .copied()
            .collect();
        buckets.sort_unstable();
        require(buckets.into_iter().eq(0..s.atoms.len()), "atom partition")?;
        require(
            self.selected.iter().all(|&i| i < s.atoms.len()) && unique(&self.selected),
            "selection",
        )?;
        let mut seen = BTreeSet::new();
        for a in &s.atoms {
            require(
                a.obs < obs.len().max(1) && seen.insert((a.obs, &a.guards)) && unique(&a.guards),
                "duplicate or orphan atom",
            )?;
        }
        let mut covered = BTreeSet::new();
        let mut indices = BTreeSet::new();
        for e in &self.evidence {
            let o = obs.get(e.obs).ok_or("orphan evidence")?;
            require(
                covered.insert(e.obs)
                    && !e.atoms.is_empty()
                    && e.at == o.start.label()
                    && e.local == self.subject.binding
                    && e.incoming == o.start.via.map(|(b, i)| format!("bb{b}[{i}]")),
                "evidence binding/cut",
            )?;
            for &i in &e.atoms {
                require(
                    indices.insert(i) && s.atoms.get(i).is_some_and(|a| a.obs == e.obs) && !s.unknown.contains(&i),
                    "invalid evidence atom",
                )?;
            }
        }
        require(
            indices.len() + s.unknown.len() == s.atoms.len(),
            "missing evidence atom",
        )
    }
}
fn unique<T: Ord>(v: &[T]) -> bool {
    v.iter().collect::<BTreeSet<_>>().len() == v.len()
}


fn evaluate(g:&paths::Graph<'_>, c:&Claim, obs:&[Obs], r:&surface::Record, slot:&str) -> Verdict {
    if r.range.is_none() {
                Verdict::Skip("unranged")
            } else if !r.qualifier.is_empty() && r.qualifier_range.is_none()
                && !(c.template.starts_with("borrow.") && r.text.starts_with(&format!("{}, ",r.qualifier))) {
                Verdict::Skip("unranged qualifier")
            } else {
        paths::judge(g,c,obs,r,slot)
    }
}
