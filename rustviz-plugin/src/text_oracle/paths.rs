//! Explore the product of the compiler CFG and a small, finite state per
//! observation. A visited state has the same possible suffixes. Keep walking
//! even after a counterexample until the path finishes. Returns and
//! returning tail calls count, as do targetless calls, ! tail
//! calls and noreturn asm (without AfterNormal). All terminators
//! that can unwind also finish at At, independently of the normal edge.
//! Infinite suffixes cannot witness either answer.
use super::*;
#[path = "fam1.rs"]
mod fam1;
#[path = "borrowing.rs"]
mod borrowing;
#[path = "relations.rs"]
mod relations;
#[path = "companions.rs"]
mod companions;
#[path = "places.rs"]
mod places;
#[path = "epochs.rs"]
mod epochs;
#[path = "staging.rs"]
mod staging;
#[path = "movement.rs"]
mod movement;
#[path = "endpoint.rs"]
mod endpoint;
#[path = "binding.rs"]
mod binding;
#[path = "owner.rs"]
mod owner;
#[path = "fam2a.rs"]
mod fam2a;
#[path = "fam2b.rs"]
mod fam2b;
#[path = "transfer_words.rs"]
mod transfer_words;
use holders::typed::{Mir, Step};
use std::collections::{HashSet, VecDeque};
use witness::{Cut, Phase};

fn whole(p: &str, l: u32) -> bool {
    p.strip_prefix('_').and_then(|s| s.parse().ok()) == Some(l)
}
fn operand(step: &Step, role: &str) -> Option<u32> {
    step.operands
        .iter()
        .find_map(|(l, k, p)| (k == role && whole(p, *l)).then_some(*l))
}
// Terminator results are committed only on normal completion.
fn destinations(step: &Step) -> impl Iterator<Item = u32> + '_ {
    step.operands.iter().filter_map(|(l, k, p)| {
        (matches!(k.as_str(), "Call" | "AsmOutput") && whole(p, *l)).then_some(*l)
    })
}
fn fmt(l: Loc) -> String {
    format!("bb{}[{}]", l.0, l.1)
}

#[derive(Debug)]
struct Switch {
    cases: BTreeMap<String, u32>,
    boolean: bool,
    option: bool,
    source: String,
    input: Option<u32>,
}
impl Switch {
    fn parse(m: &Mir, at: Loc, s: &Step) -> Option<Self> {
        let (_, targets) = s.stmt.strip_prefix("switchInt(")?.split_once(") -> [")?;
        let cases = targets
            .strip_suffix("];")?
            .split(", ")
            .map(|arm| {
                let (label, bb) = arm.split_once(": bb")?;
                Some((label.to_owned(), bb.parse().ok()?))
            })
            .collect::<Option<BTreeMap<_, _>>>()?;
        let local = operand(s, "Move").or_else(|| operand(s, "Copy"));
        let def = local.and_then(|l| {
            m.steps.range((at.0, 0)..at).rev().map(|(_, step)| step).find(|t| {
                t.defs.contains(&l)
                    || t.operands
                        .iter()
                        .any(|(i, k, _)| *i == l && matches!(k.as_str(), "Borrow" | "RawBorrow"))
            })
        });
        let input = match def {
            Some(step) if step.stmt.starts_with(&format!("_{} = copy ", local?)) => operand(step, "Copy"),
            None => local,
            _ => None,
        };
        Some(Self {
            cases,
            input,
            boolean: local.is_some_and(|l| m.bools.contains(&l)),
            option: def.is_some_and(|s| s.flag == "option"),
            source: s.switch_source.clone(),
        })
    }
    fn target(&self, val: u32) -> Option<u32> {
        self.cases
            .get(&val.to_string())
            .or_else(|| self.cases.get("otherwise"))
            .copied()
    }
    fn guard(&self, val: &str) -> Option<u32> {
        let key = if val == "Otherwise" {
            "otherwise"
        } else {
            val.strip_prefix("Case(")?.strip_suffix(')')?
        };
        let &bb = self.cases.get(key)?;
        (self.cases.values().filter(|&&v| v == bb).count() == 1).then_some(bb)
    }
}

pub(super) struct Graph<'a> {
    pub(super) b: &'a Body,
    bodies: &'a [Body],
    owners: Option<owner::Owners>,
    switches: BTreeMap<Loc, Switch>,
    panic_exits: BTreeSet<Loc>,
    joins: BTreeSet<Loc>,
    edges: BTreeMap<u32, (Loc, Vec<Loc>)>,
}
impl<'a> Graph<'a> {
    pub fn new(b: &'a Body, bodies: &'a [Body]) -> Self {
        let mut edges = BTreeMap::new();
        let mut switches = BTreeMap::new();
        let mut panic_exits = BTreeSet::new();
        for (&at, s) in &b.mir.steps {
            if let Some(sw) = Switch::parse(&b.mir, at, s) {
                switches.insert(at, sw);
            }
            if b.mir.steps.contains_key(&(at.0, at.1 + 1)) {
                continue;
            }
            let mut succ = b.succ.get(&at).cloned().unwrap_or_default();
            succ.sort();
            succ.dedup();
            if let Some(&imag) = b.mir.imaginary.get(&at.0) {
                if succ.len() > 1 {
                    succ.retain(|l| l.0 != imag)
                }
            }
            // Keep both sides of tests and assertions. Their operands
            // can be constants, but a claim must hold on each CFG path.
            if s.may_unwind {
                panic_exits.insert(at);
            }
            edges.insert(at.0, (at, succ));
        }
        // The borrow checker visits both alternatives of a later
        // test even when it reads the same argument as an earlier one.
        // A formatting or two-phase borrow may cross several calls.
        // Index joins once instead of searching all edges per argument.
        let mut destinations = BTreeSet::new();
        let mut joins = BTreeSet::new();
        for &to in edges.values().flat_map(|(_, succ)| succ) {
            if !destinations.insert(to) {
                joins.insert(to);
            }
        }
        Self {
            b,
            bodies,
            joins,
            owners: owner::Owners::new(&b.mir, &edges),
            edges,
            switches,
            panic_exits,
        }
    }
    fn valid(&self, o: &Obs) -> bool {
        let edge = |a, b| self.b.succ.get(&a).is_some_and(|v| v.contains(&b));
        std::iter::once(&o.start).chain(&o.stops).chain(&o.avoid).all(|c| {
            self.b.mir.steps.get(&c.at).is_some_and(|s| !s.stmt.is_empty()) && c.via.is_none_or(|a| edge(a, c.at))
        }) && o
            .arms
            .iter()
            .all(|group| group.iter().any(|e| e.2) && group.iter().all(|&(a, b, _)| edge(a, b)))
    }
}

type Edge = (Loc, u32);
#[derive(Debug, Default)]
struct Scope {
    tests: Vec<Edge>,
    except: bool,
    some: bool,
}
impl Scope {
    fn includes(&self, st: &State) -> bool {
        self.except ^ self.tests.iter().all(|(l, t)| st.choices.get(l) == Some(t))
    }
}

fn words(c: &Claim, slot: &str, r: &surface::Record) -> Result<String, &'static str> {
    let t = r.text.trim_end_matches('.');
    let mut condition = r.qualifier.clone();
    let ok = match c.template.as_str() {
        "owns" => t == format!("{slot} is the owner of the resource") || t == format!("{slot} holds a value"),
        "scope_end" => [
            "",
            " at the end of each pass; nothing is dropped",
            " at the end of each pass that gets this far; nothing is dropped",
        ]
        .iter()
        .any(|extra| t == format!("{slot} goes out of scope{extra}")),
        "moved" => [
            format!("Move from {slot}"),
            format!("move from {slot}"),
            format!("Closure capture (move) from {slot}"),
            format!("{slot} is moved into"),
            format!("{slot} is moved into the call"),
        ]
        .contains(&t.to_string()) || t.starts_with(&format!("Move from {slot} to ")),
        "moved.unusable" => t == "can't be used after it",
        "init.staged" => {
            staging::description(t, slot).is_some()
                || t == format!("After the branches join, {slot} holds this value")
                || ["loop", "block"]
                    .iter()
                    .any(|k| t == format!("{slot} is initialized with it when the {k} ends"))
        }
        _ => {
            let mut ok = false;
            for what in ["reference", "value"] {
                let base = format!("This is the last use of this {what} in {slot}");
                let old = match c.template.as_str() {
                    "last_use.some" => {
                        format!("On some paths from here, this is the last use of this {what} in {slot}")
                    }
                    "last_use.one" => format!("{base} on one control-flow path"),
                    _ => format!("{base} on this path"),
                };
                if let Some(v) = &c.computed {
                    if v.old != format!("{old}.") {
                        continue;
                    }
                    if t == base {
                        ok = true
                    } else if let Some(prefix) = t.strip_suffix(&format!(": {base}")) {
                        condition = prefix.to_owned();
                        ok = true
                    } else if let Some(rest) = t.strip_prefix(&format!("{base}, except ")) {
                        condition = format!("except {rest}");
                        ok = true
                    }
                } else if t == old {
                    ok = true
                } else if c.template == "last_use.one" && t.strip_prefix("If the pattern matches: ") == Some(&old) {
                    condition = "If the pattern matches".into();
                    ok = true
                }
            }
            if c.computed.is_none()&&c.template=="last_use.path"&&["shared","mutable"].iter().any(|k|["function","closure"].iter().any(|f|
                t==format!("{slot}'s last use of the caller's {k} reference in this {f}; the caller's borrow continues at least until the call returns"))){ok=true}
            ok
        }
    };
    if !ok {
        return Err("unrecognized sentence/slot");
    }
    Ok(condition)
}

impl Graph<'_> {
    // Only uniquely identifiable compiler decisions may be named. An
    // asserted leg number is a renderer id, never a CFG edge.
    fn scope(&self, condition: &str, some: bool) -> Option<Scope> {
        let mut scope = Scope {
            some,
            ..Default::default()
        };
        if condition.is_empty() {
            return Some(scope);
        }
        scope.except = condition.starts_with("except ");
        let cond = condition.trim_start_matches("except ");
        // A second test narrows a single exception. Reject the ambiguous
        // "except ... and if ..." form even when its atoms happen to agree.
        let terms: Vec<_> = if scope.except {
            if cond.contains(" and ") {
                return None;
            }
            cond.split(" when ").collect()
        } else {
            cond.split(", and ").collect()
        };
        for term in terms {
            if let Some(vals) = nested_bool_arms(term) {
                let chain = self.unique_nested_bool_chain(&vals)?;
                scope.tests.extend(chain);
                continue;
            }
            let mut choices = self.switches.iter().filter_map(|(&at, s)| {
                let v = match term {
                    "On the If path" | "on the If path" | "If branch" if s.boolean => 1,
                    "On the Else path" | "Else branch" if s.boolean => 0,
                    "If the pattern matches" | "the pattern matches" if s.option && s.source.starts_with("Some(") => 1,
                    "If the pattern doesn't match" | "if the pattern doesn't match" | "the pattern doesn't match"
                        if s.option && s.source.starts_with("Some(") =>
                    {
                        0
                    }
                    _ if s.boolean && !s.source.is_empty() && term == format!("If {} is false", s.source) => 0,
                    _ if s.boolean && !s.source.is_empty() && term == format!("If {} is true", s.source) => 1,
                    _ => return None,
                };
                Some((at, s.target(v)?))
            });
            let e = choices.next()?;
            if let Some(other) = choices.next() {
                // The same argument may be tested again within the
                // named arm. Require its outer edge to dominate every
                // such occurrence. Still visit both outcomes inside.
                let ((outer, _), selected) = e;
                let sw = &self.switches[&e.0];
                let input = sw.input?;
                if !sw.boolean || input == 0 || input > self.b.mir.args
                    || sw.source.is_empty()
                    || (term != format!("If {} is true", sw.source) && term != format!("If {} is false", sw.source))
                    || self.b.mir.steps.values().any(|s| {
                        s.defs.contains(&input) || s.operands.iter().any(|(v, k, _)| {
                            *v == input && matches!(k.as_str(), "Borrow" | "RawBorrow")
                        })
                    })
                    || !std::iter::once(other).chain(choices).all(|(at, _)| {
                        let inner = &self.switches[&at];
                        inner.boolean && inner.input == Some(input)
                            && !fam1::reaches(self, 0, at.0, Some(outer))
                            && self.edges[&outer].1.iter().all(|to| {
                                to.0 == selected || !fam1::reaches(self, to.0, at.0, None)
                            })
                    })
                {
                    return None;
                }
            }
            scope.tests.push(e);
        }
        Some(scope)
    }

    /// True iff `outer` (taking edge `selected`) strictly dominates `target_bb`
    /// and no other successor of `outer` can reach `target_bb`.
    pub(crate) fn switch_strictly_encloses(&self, outer: Loc, selected: u32, target_bb: u32) -> bool {
        outer.0 != target_bb
            && !fam1::reaches(self, 0, target_bb, Some(outer.0))
            && fam1::reaches(self, selected, target_bb, None)
            && self.edges.get(&outer.0).is_some_and(|(_, succs)| {
                succs
                    .iter()
                    .all(|&(to, _)| to == selected || !fam1::reaches(self, to, target_bb, None))
            })
    }

    /// Find the unique strictly-nested chain of boolean switches matching `vals`
    /// (outermost to innermost, with no enclosing switch above the first and no
    /// intervening switch between consecutive levels). Fail-closed if 0 or >1.
    fn unique_nested_bool_chain(&self, vals: &[u128]) -> Option<Vec<(Loc, u32)>> {
        if vals.len() < 2 || vals.len() > 5 {
            return None;
        }
        let bool_sws: Vec<(Loc, u32, u32)> = self
            .switches
            .iter()
            .filter_map(|(&at, sw)| {
                if !sw.boolean {
                    return None;
                }
                Some((at, sw.target(0)?, sw.target(1)?))
            })
            .collect();
        let any_encloses = |target_bb: u32| -> bool {
            self.switches.iter().any(|(&at, _)| {
                self.edges.get(&at.0).is_some_and(|(_, succs)| {
                    succs
                        .iter()
                        .any(|&(to, _)| self.switch_strictly_encloses(at, to, target_bb))
                })
            })
        };
        let has_between = |outer: Loc, selected: u32, inner_bb: u32| -> bool {
            self.switches.iter().any(|(&mid, _)| {
                mid != outer
                    && mid.0 != inner_bb
                    && self.switch_strictly_encloses(outer, selected, mid.0)
                    && self.edges.get(&mid.0).is_some_and(|(_, succs)| {
                        succs
                            .iter()
                            .any(|&(to, _)| self.switch_strictly_encloses(mid, to, inner_bb))
                    })
            })
        };
        let pick = |sw: (Loc, u32, u32), val: u128| if val == 1 { sw.2 } else { sw.1 };
        let mut chains: Vec<Vec<(Loc, u32)>> = bool_sws
            .iter()
            .filter(|&&(at, _, _)| !any_encloses(at.0))
            .map(|&sw| vec![(sw.0, pick(sw, vals[0]))])
            .collect();
        for &v in &vals[1..] {
            let mut next = Vec::new();
            for chain in chains {
                let &(prev_loc, prev_sel) = chain.last().unwrap();
                for &sw in &bool_sws {
                    if chain.iter().any(|&(l, _)| l == sw.0) {
                        continue;
                    }
                    if self.switch_strictly_encloses(prev_loc, prev_sel, sw.0.0)
                        && !has_between(prev_loc, prev_sel, sw.0.0)
                    {
                        let mut c = chain.clone();
                        c.push((sw.0, pick(sw, v)));
                        next.push(c);
                    }
                }
            }
            chains = next;
            if chains.is_empty() {
                return None;
            }
        }
        if chains.len() != 1 {
            return None;
        }
        let chain = chains.pop().unwrap();
        // Reject a statically contradictory chain (e.g. `if a { ... else if a { } else { ... } }`)
        // where two switches test the same unmodified boolean local with opposite outcomes:
        // no runtime execution can enter that branch, and a path-insensitive CFG walk would
        // treat the dead branch as reachable.
        let unmodified = |input: u32| -> bool {
            !self.b.mir.steps.values().any(|s| {
                s.defs.contains(&input)
                    || s.operands
                        .iter()
                        .any(|(v, k, _)| *v == input && matches!(k.as_str(), "Borrow" | "RawBorrow"))
            })
        };
        for i in 0..chain.len() {
            let Some(inp_i) = self.switches.get(&chain[i].0).and_then(|s| s.input) else {
                continue;
            };
            for j in (i + 1)..chain.len() {
                if vals[i] != vals[j]
                    && self.switches.get(&chain[j].0).and_then(|s| s.input) == Some(inp_i)
                    && unmodified(inp_i)
                {
                    return None;
                }
            }
        }
        Some(chain)
    }
}

/// Parse `"On the A_1 / ... / A_k path"` (`k >= 2`) where each segment is `"If"` (`1`)
/// or `"Else"` (`0`).
pub(crate) fn nested_bool_arms(q: &str) -> Option<Vec<u128>> {
    let body = q.strip_prefix("On the ")?.strip_suffix(" path")?;
    if !body.contains(" / ") {
        return None;
    }
    let mut vals = Vec::new();
    for seg in body.split(" / ") {
        match seg {
            "If" => vals.push(1),
            "Else" => vals.push(0),
            _ => return None,
        }
    }
    (vals.len() >= 2).then_some(vals)
}

#[derive(Clone, Debug, Default, Hash, Eq, PartialEq)]
struct State {
    // Source generation (direct aliases of &local), and value provenance
    // through temporary moves. Neither relation is transitive through calls.
    pending: BTreeSet<u32>,
    fields: BTreeSet<(u32, usize)>,
    aliases: BTreeSet<u32>,
    carried: BTreeSet<u32>,
    loss: Option<Loc>,
    live: bool,
    initialized: u64,
    started: bool,
    stopped: bool,
    bad: Option<Loc>,
    finished: bool,
    handoff: Option<u32>,
    arms: Vec<bool>,
    choices: BTreeMap<Loc, u32>,
}
impl State {
    fn update(
        &mut self,
        m: &Mir,
        at: Loc,
        l: u32,
        last: bool,
        moved: bool,
        whole_value: bool,
        layout: Option<&places::Layout>,
    ) {
        let s = &m.steps[&at];
        // Moves take effect at the call. Only the returning state gets
        // the new value, after the possible failure has been recorded.
        let written = operand(s, "Store");
        let defines = |i: &u32| s.defs.contains(i) && !destinations(s).any(|d| d == *i);
        let borrow = s
            .operands
            .iter()
            .any(|(i, k, p)| *i == l && whole(p, l) && matches!(k.as_str(), "Borrow" | "SharedBorrow"));
        let moving = |i: u32| s.operands.iter().any(|(j, k, p)| *j == i && k == "Move" && whole(p, i));
        // Follow tuple packing/unpacking by field. Never transfer
        // provenance to a sibling just because the aggregate moved.
        let mut carries = moved
            && (moving(l)
                || self.carried.iter().any(|&i| moving(i))
                || self.fields.iter().any(|(i, f)| {
                    s.operands
                        .iter()
                        .any(|(j, k, p)| j == i && k == "Move" && p.starts_with(&format!("(_{i}.{f}: ")))
                }));
        if moved {
            self.fields.retain(|(i, _)| !defines(i) && !moving(*i));
            if carries && s.flag == "aggregate" {
                if let Some((_, items)) = s.stmt.split_once(" = (") {
                    for (f, item) in items.trim_end_matches(");").split(", ").enumerate() {
                        if let Some(v) = item.strip_prefix("move _").and_then(|v| v.parse::<u32>().ok()) {
                            if let Some(w) = written.filter(|_| v == l || self.carried.contains(&v)) {
                                self.fields.insert((w, f));
                            }
                        }
                    }
                }
                carries = false;
            }
        }
        if moved {
            self.carried.retain(|i| !moving(*i) && !defines(i));
        }
        if last {
            self.aliases.retain(|i| !defines(i));
        }
        if let Some(w) = written {
            if borrow && last {
                self.aliases.insert(w);
            }
            if carries && !m.names.contains_key(&w) {
                self.carried.insert(w);
            }
        }
        let old = self.live;
        // A partial move or drop invalidates the whole-value proof
        // from this cut, even for a field other than the one displayed.
        // Only a new whole installation can restore it.
        let lost = if whole_value {
            s.operands.iter().any(|(v, k, _)| *v == l && matches!(k.as_str(), "Move" | "Drop"))
        } else {
            moving(l) || operand(s, "Drop") == Some(l) && s.flag != "replace"
        };
        if lost || defines(&l) {
            self.live = false;
        }
        if written == Some(l) {
            self.live = true;
            self.loss = None;
        }
        if let Some(layout) = layout {
            layout.apply(at, self, false);
        }
        if old && !self.live {
            self.loss = Some(at);
        }
    }
    fn reads(&self, m: &Mir, at: Loc, start: Loc, l: u32) -> bool {
        let s = &m.steps[&at];
        if s.stmt.starts_with("FakeRead(") || s.stmt.starts_with("AscribeUserType(") {
            return false;
        }
        if s.uses.contains(&l) || s.operands.iter().any(|(i, k, _)| *i == l && k == "PlaceMention") {
            return true;
        }
        self.aliases.iter().any(|i| {
            if !s.uses.contains(i) {
                return false;
            }
            // A fresh unnamed temporary consumed by the same source
            // expression is one use. Check actual rustc spans, not rows.
            let origin = m.steps[&start].span;
            let same = at == (start.0, start.1 + 1) && origin.0 < origin.1 && origin == s.span;
            let packed = s.flag == "aggregate"
                && s.expansion
                && s.origin.0 <= origin.0
                && origin.1 <= s.origin.1
                && s.operands.iter().any(|(v, k, _)| v == i && k == "Move");
            !(self.handoff == Some(*i) && (same || packed))
        })
    }
}

#[derive(Default)]
struct Results {
    yes: Option<String>,
    no: Option<String>,
    partition: Option<String>,
}
impl Graph<'_> {
    fn walk(
        &self,
        c: &Claim,
        l: u32,
        obs: &Obs,
        index: usize,
        scope: &Scope,
        out: &mut Results,
        monitor_storage: bool,
    ) -> Result<(), &'static str> {
        let m = &self.b.mir;
        let last = c.template.starts_with("last_use") || c.template == "binding.last";
        let loans = if last { fam1::roots(self.b, l) } else { BTreeMap::new() };
        let moved = c.template.starts_with("moved");
        let init = c.template == "init.staged";
        let whole_value = binding::monitors_initialization(c)
            || c.template == "binding.install"
            || monitor_storage;
        let owns = c.template == "owns" || whole_value;
        let layout = if whole_value {
            places::Layout::new(
                m,
                l,
                if c.template == "binding.lent" {
                    &[]
                } else {
                    &c.subject.fields
                },
            )
        } else {
            None
        };
        let end = c.template == "scope_end";
        let completion = c.completion.as_deref().and_then(witness::loc);
        if init
            && !completion.and_then(|v| m.steps.get(&v)).is_some_and(|s| {
                s.stmt.starts_with("FakeRead(ForLet(") && s.operands.iter().any(|(i, _, p)| *i == l && whole(p, l))
            })
        {
            return Err("unidentified let completion");
        }
        let mut decisions: BTreeSet<_> = scope.tests.iter().map(|e| e.0).collect();
        let mut atoms = vec![];
        for (i, a) in c.support.atoms.iter().enumerate().filter(|(_, a)| a.obs == index) {
            let mut tests = vec![];
            for guard in &a.guards {
                let (pt, label) = guard
                    .strip_prefix("Edge { epoch: Outside, at: ")
                    .and_then(|v| v.strip_suffix(" }"))
                    .and_then(|v| v.split_once(", value: "))
                    .ok_or("unsupported guard epoch")?;
                let loc = witness::loc(pt).ok_or("guard location")?;
                let bb = self
                    .switches
                    .get(&loc)
                    .and_then(|s| s.guard(label))
                    .ok_or("unidentified switch outcome")?;
                decisions.insert(loc);
                tests.push((loc, bb));
            }
            atoms.push((i, tests, 0u8));
        }
        if owns && decisions.is_empty() && atoms.len()==1
            && (c.support.yes.contains(&atoms[0].0) || c.support.unknown.contains(&atoms[0].0)) {
            if let Some(proof) = self.owners.as_ref().and_then(|v|v.prove(self,l,obs)) {
                out.yes.get_or_insert(proof);
                return Ok(());
            }
        }
        let mut seen = HashSet::new();
        let mut q = VecDeque::new();
        let mut sample = None;
        // A conditional in a cycle needs a visit identity. A later
        // iteration's decision cannot constrain the current observation.
        for &(loc, _) in &scope.tests {
            let mut todo = vec![loc.0];
            let mut visited = BTreeSet::new();
            while let Some(b) = todo.pop() {
                if visited.insert(b) {
                    for to in &self.edges[&b].1 {
                        if to.0 == loc.0 {
                            return Err("conditional loop visit");
                        }
                        todo.push(to.0);
                    }
                }
            }
        }
        q.push_back((
            0,
            None,
            State {
                initialized: layout.as_ref().filter(|_| l <= m.args).map_or(0, |v| v.all),
                live: l <= m.args,
                arms: vec![false; obs.arms.len()],
                ..Default::default()
            },
            vec![],
        ));
        let mut reached = false;
        let mut unprobed = false;
        while let Some((bb, via, st, mut path)) = q.pop_front() {
            if !seen.insert((bb, via, st.clone())) {
                continue;
            }
            if seen.len() > 20000 {
                return Err("state budget");
            }
            let &(term, ref succ) = self.edges.get(&bb).ok_or("no block")?;
            path.push(bb);
            // Fork at every visit, including after a loop backedge. The
            // prefix remains available for choosing a later observation.
            let mut states = vec![st];
            let mut failures = Vec::new();
            for (at, s) in m.steps.range((bb, 0)..=term) {
                let at = *at;
                if (owns || end)
                    && !self.panic_exits.contains(&at)
                    && at != obs.start.at
                    && !obs.avoid.iter().chain(&obs.stops).any(|c| c.at == at)
                    && (end || (!s.defs.contains(&l) && !s.operands.iter().any(|(v, _, _)| *v == l)))
                {
                    continue;
                }
                let incoming = if at.1 == 0 { via } else { Some((bb, at.1 - 1)) };
                let matches = |cut: Cut, phase| {
                    cut.at == at && cut.phase == phase && cut.via.is_none_or(|from| incoming == Some(from))
                };
                for phase in [Phase::Before, Phase::At, Phase::AfterNormal] {
                    // Snapshot after At, before applying any successful
                    // edge observations to the continuing states.
                    if phase == Phase::AfterNormal && self.panic_exits.contains(&at) {
                        failures.clone_from(&states);
                    }
                    if phase == Phase::AfterNormal && s.flag == "diverges" {
                        continue;
                    }
                    for dst in destinations(s).filter(|_| phase == Phase::AfterNormal) {
                        for st in &mut states {
                            st.aliases.remove(&dst);
                            st.carried.remove(&dst);
                            st.fields.retain(|(i, _)| *i != dst);
                            if dst == l {
                                st.live = true;
                                st.loss = None;
                                if last && st.started {
                                    st.finished = true;
                                }
                            }
                        }
                    }
                    if phase == Phase::AfterNormal {
                        if let Some(layout) = &layout {
                            for st in &mut states {
                                layout.apply(at, st, true);
                            }
                        }
                    }
                    let start = matches(obs.start, phase);
                    let mut prefix = None;
                    states.retain_mut(|st| {
                        let first = start && !st.started;
                        if st.started && !st.stopped && (owns || init) {
                            if obs.stops.iter().any(|&cut| matches(cut, phase)) {
                                if !st.arms.iter().all(|&v| v) {
                                    return false;
                                }
                                st.stopped = true;
                            } else if start || obs.avoid.iter().any(|&cut| matches(cut, phase)) {
                                return false;
                            }
                        }
                        if first {
                            prefix = Some(st.clone());
                            st.started = true;
                            if end {
                                let dead = s.stmt == format!("StorageDead(_{l});") || l <= m.args && s.flag == "return";
                                if !dead {
                                    st.bad = Some(at)
                                }
                                st.finished = true;
                            }
                            if moved {
                                let movement = s.operands.iter().any(|(i, k, p)| {
                                    k == "Move" && whole(p, *i) && (*i == l || st.carried.contains(i))
                                });
                                if !movement {
                                    st.bad = Some(at)
                                }
                                // If the source was refilled during argument evaluation,
                                // require a real subsequent use to refute unusability.
                                st.finished = !movement
                                    || c.template != "moved.unusable"
                                    || !st.live
                                    || s.operands.iter().any(|(v, k, _)| *v == l && k == "Move");
                            }
                        }
                        if owns && st.started && !st.stopped && !st.live {
                            st.bad.get_or_insert(at);
                        }
                        // Arrival on an edge and Before at its target share
                        // one cut. Do not wait for the next loop iteration.
                        if first && (owns || init) && (obs.stops.is_empty()
                            || obs.stops.iter().any(|&cut| matches(cut, phase))) {
                            if !st.arms.iter().all(|&v| v) {
                                return false;
                            }
                            st.stopped = true;
                        }
                        if phase == Phase::At {
                            if moved && st.started && !first && !st.finished {
                                if s.uses.contains(&l) && !s.stmt.starts_with("FakeRead(") {
                                    st.bad = Some(at);
                                    st.finished = true;
                                }
                            }
                            if init && st.started && !st.finished && Some(at) == completion {
                                if !st.live {
                                    st.bad = Some(at)
                                }
                                st.finished = true;
                            }
                            if last && st.started && !st.finished {
                                let read = st.reads(m, at, obs.start.at, l) || !first &&
                                    st.pending.iter().any(|k| loans[k].contains(&at));
                                if first != read {
                                    st.bad = Some(at);
                                    st.finished = true;
                                }
                                if s.defs.contains(&l) && !destinations(s).any(|d| d == l) {
                                    st.finished = true;
                                }
                                if st.handoff.is_some_and(|i| s.uses.contains(&i) || s.defs.contains(&i)) || at == term {
                                    st.handoff = None;
                                }
                            }
                            if !st.finished && !end && (!owns || !st.stopped) {
                                fam1::advance(self.b, &loans, at, st);
                                st.update(m, at, l, last, moved, whole_value, layout.as_ref());
                                if first && last {
                                    st.handoff = operand(s, "Store")
                                        .filter(|w| st.aliases.contains(w) && !m.names.contains_key(w));
                                }
                            }
                        }
                        true
                    });
                    if let Some(mut p) = prefix {
                        if phase == Phase::At {
                            fam1::advance(self.b, &loans, at, &mut p);
                            p.update(m, at, l, last, moved, whole_value, layout.as_ref());
                        }
                        states.push(p);
                    }
                }
            }
            for (st, failed) in states.into_iter().map(|s| (s, false)).chain(failures.into_iter().map(|s| (s, true))) {
                if (failed || matches!(m.steps[&term].flag.as_str(), "return" | "diverges"))
                    && st.started && (!obs.drawn || st.stopped)
                {
                    // A staged sentence promises storage *after* the
                    // join. An interruption before ForLet witnesses
                    // neither answer. Still require a positive witness,
                    // and count a normal return bypassing the join.
                    if init && !st.finished && (failed || m.steps[&term].flag == "diverges") {
                        continue;
                    }
                    if moved && !st.finished {
                        // An unwind can leave no opportunity to use a
                        // replacement. Keep looking for a counterexample
                        // on the return path before reporting uncertainty.
                        unprobed = true;
                        continue;
                    }
                    reached = true;
                    let bad = st.bad.or((init && !st.finished).then_some(term));
                    let proof = || {
                        let mut msg = format!("{} {} via {path:?}", fmt(obs.start.at), m.steps[&obs.start.at].stmt);
                        for (&loc, &bb) in &st.choices {
                            msg.push_str(&format!("; {} {} => bb{bb}", fmt(loc), m.steps[&loc].stmt));
                        }
                        if owns && bad.is_some() {
                            if let Some(loss) = st.loss {
                                msg.push_str(&format!("; lost at {} {}", fmt(loss), m.steps[&loss].stmt));
                            }
                        }
                        if let Some(pt) = bad {
                            msg.push_str(&format!("; counterexample {} {}", fmt(pt), m.steps[&pt].stmt));
                        }
                        msg
                    };
                    if sample.is_none() {
                        sample = Some(proof());
                    }
                    if c.computed.is_some() && scope.includes(&st) != bad.is_none() {
                        out.partition = Some(format!("computed guard mismatch: {}", proof()));
                    }
                    if scope.includes(&st) {
                        let slot = if bad.is_some() { &mut out.no } else { &mut out.yes };
                        if slot.is_none() {
                            *slot = Some(proof());
                        }
                    }
                    let mut n = 0;
                    for (_, tests, bits) in &mut atoms {
                        if tests.iter().all(|(a, b)| st.choices.get(a) == Some(b)) {
                            *bits |= if bad.is_some() { 2 } else { 1 };
                            n += 1;
                        }
                    }
                    if n != 1 && !atoms.is_empty() {
                        out.partition = Some(format!("partition matches {n} atoms: {}", proof()));
                    }
                }
                if failed {
                    continue;
                }
                for &to in succ {
                    let mut st = st.clone();
                    if decisions.contains(&term) {
                        st.choices.insert(term, to.0);
                    }
                    for (i, group) in obs.arms.iter().enumerate() {
                        if let Some((_, _, v)) = group.iter().find(|(a, b, _)| *a == term && *b == to) {
                            st.arms[i] = *v;
                        }
                    }
                    q.push_back((to.0, Some(term), st, path.clone()));
                }
            }
        }
        if unprobed {
            return Err("unprobed replacement usability");
        }
        if !reached {
            return Err("no finished observation");
        }
        // The producer may have an empty partition for a guard.
        // Without that denominator, never pass
        // a solver claim. Binding checks have no solver partition and
        // quantify directly over the entire observed domain above.
        if atoms.is_empty() && !whole_value && c.template != "binding.last" {
            return Err("no support for observation");
        }
        for (i, _, bits) in atoms {
            let expected = if c.support.yes.contains(&i) {
                1
            } else if c.support.no.contains(&i) {
                2
            } else if c.support.maybe.contains(&i) {
                3
            } else {
                continue;
            };
            // An opaque iterator in the producer admits the zero-trip path.
            if bits != expected {
                out.partition = Some(format!(
                    "atom {i}: expected mask {expected}, witnessed {bits}; {}",
                    sample.as_deref().unwrap()
                ));
            }
        }
        Ok(())
    }
}

// Also used when replaying older arrows split into "Move
// from x" and " to f". Require the actual call at this observation,
// consuming x or the very temporary filled by the preceding move.
// An unrelated call on the same line or a differently named function
// cannot certify the clipped source. This never upgrades a failed or
// skipped movement proof and gives no credit to an unclaimed fragment.
pub(super) fn movement_target(
    g: &Graph<'_>,
    c: &Claim,
    obs: &[Obs],
    slot: &str,
    r: &surface::Record,
) -> Option<String> {
    let m = &g.b.mir;
    let prefix = format!("Move from {slot}");
    let name = if r.text == prefix {
        r.destination.as_deref()?
    } else {
        r.text.strip_prefix(&prefix)?.strip_prefix(" to ")?
    };
    if c.template != "moved"
        || name.is_empty()
        || !r.qualifier.is_empty()
        || r.kind != "arrow"
        || obs
            .iter()
            .any(|o| o.start.phase != Phase::At || o.start.via.is_some() || !o.stops.is_empty())
    {
        return None;
    }
    let l = c.subject.binding;
    let (src, at) = match obs {
        [one] => (l, one.start.at),
        [first, second] => {
            let a = first.start.at;
            let b = second.start.at;
            let step = m.steps.get(&a)?;
            if b != (a.0, a.1 + 1)
                || step.operation != "use"
                || !matches!(step.inputs.as_slice(),[i] if i.local==l && i.mode=="move" && i.path=="_")
            {
                return None;
            }
            let tmp = operand(step, "Store")?;
            if m.bindings.contains_key(&tmp) || m.exposed.contains_key(&tmp) {
                return None;
            }
            (tmp, b)
        }
        _ => return None,
    };
    let call = m.steps.get(&at)?;
    if !call.operation.starts_with("call:") {
        return movement::stored(g, at, src, name);
    }
    let f = call.operation.strip_prefix("call:")?;
    let method = call.method && call.inputs.first().is_some_and(|i|
        i.index == 0 && i.local == src && i.path == "_" && i.mode == "move")
        && name == format!("{slot}.{}()", f.rsplit("::").next()?);
    if !(f == name || f.rsplit("::").next() == Some(name) || method)
        || !call
            .inputs
            .iter()
            .any(|i| i.local == src && i.path == "_" && i.mode == "move")
    {
        return None;
    }
    Some(format!("full arrow to {name} at {} {}", fmt(at), call.stmt))
}

pub(super) fn judge(graph: &Graph<'_>, c: &Claim, obs: &[Obs], r: &surface::Record, slot: &str) -> Verdict {
    let result = judge_claim(graph, c, obs, r, slot);
    if matches!(result, Verdict::Pass(_)) {
        let m = &graph.b.mir;
        let t = r.text.trim_end_matches('.');
        match c.template.as_str() {
            "owns" if t.ends_with("the resource")
                && !m.param_drop.contains(&c.subject.binding)
                && !m.bindings.get(&c.subject.binding).is_some_and(|b| b.resource) => {
                return Verdict::Skip("no guaranteed resource payload");
            }
            // StorageDead alone proves neither a trip count nor an
            // absence of destruction on the path leading to that point.
            "scope_end" if t.ends_with("nothing is dropped") => {
                return Verdict::Skip("unproved iteration scope");
            }
            "init.staged" if staging::description(t, slot)
                .is_some_and(|label| staging::proves(graph, c, obs, label).is_none()) =>
            {
                return Verdict::Skip("unproved arm value");
            }
            // ForLet and liveness establish completion. A branch join
            // additionally requires distinct incoming compiler edges.
            // A block/loop label needs a separate proof.
            "init.staged"
                if !t.ends_with(&format!("After the branches join, {slot} holds this value"))
                    || !c
                        .completion
                        .as_deref()
                        .and_then(witness::loc)
                        .is_some_and(|(bb, _)| graph.joins.contains(&(bb, 0))) =>
            {
                return Verdict::Skip("unproved staged join");
            }
            "moved" if t.starts_with(&format!("Move from {slot} to ")) => {
                return movement_target(graph, c, obs, slot, r)
                    .map_or(Verdict::Skip("unproved move destination"), Verdict::Pass);
            }
            "moved"
                if t.starts_with("Closure capture")
                    && obs
                        .iter()
                        .any(|o| m.steps[&o.start.at].operation != "closure") =>
            {
                return Verdict::Skip("move outside closure construction");
            }
            "moved"
                if t.ends_with("into the call")
                    && obs
                        .iter()
                        .any(|o| !m.steps[&o.start.at].operation.starts_with("call:")) =>
            {
                return Verdict::Skip("indirect move into a call");
            }
            _ => {}
        }
    }
    // A whole-local path proof cannot certify an intact aggregate
    // after a projected move. Only veto a positive here: loss of an
    // opaque leaf (e.g. a Box dereference) needn't be a counterexample.
    if c.template == "owns"
        && matches!(result, Verdict::Pass(_))
        && graph.b.mir.parts.contains(&c.subject.binding)
        && binding::initialized(graph, c, obs, c.subject.binding).is_none()
    {
        return Verdict::Skip("whole value after projected effects");
    }
    if matches!(result, Verdict::Pass(_)) && fam1::uncertain_identity(graph, c, obs, r) {
        return Verdict::Skip("reference identity unproven");
    }
    result
}

fn judge_claim(graph: &Graph<'_>, c: &Claim, obs: &[Obs], r: &surface::Record, slot: &str) -> Verdict {
    use Verdict::*;
    let m = &graph.b.mir;
    if c.function != m.function {
        return Skip("compiler path mismatch");
    }
    if obs.is_empty() || c.marks.is_empty() {
        return Skip("unresolved mark");
    }
    if matches!(c.template.as_str(), "borrow.restriction" | "borrow.target" | "format.implicit"
        | "init.source" | "init.second" | "binding.assignment" | "transfer.write" | "transfer.result"
        | "format.retained" | "init.producer" | "binding.flag" | "borrow.source"
        | "borrow.release" | "borrow.preserved" | "binding.read" | "binding.write"
        | "binding.referent" | "binding.initial" | "binding.sharer" | "binding.restricted"
        | "borrow.receiver" | "borrow.autoref" | "borrow.read" | "borrow.write"
        | "borrow.projection" | "borrow.method" | "borrow.duration" | "transfer.payload"
        | "binding.contents" | "binding.member" | "binding.destruction") {
        return companions::judge(graph, c, obs, r, slot);
    }
    if matches!(c.template.as_str(), "borrow.issue" | "borrow.parameter" | "borrow.caller" | "borrow.type") {return borrowing::judge(graph,c,obs,r,slot)}
    if c.template.starts_with("binding.") {
        return binding::judge(graph,c,obs,r,slot)
    }
    if c.template.starts_with("flow.") { return fam2a::judge(graph,c,obs,r,slot); }
    if c.template.starts_with("borrow.") {
        return fam1::judge(graph, c, obs, r, slot);
    }
    // Same-depth sibling bindings can have a private column separator.
    // Check the compiler-local identity first, then its printed spelling.
    let slot = slot.trim_end_matches('\u{e000}');
    if m.names.get(&c.subject.binding).map(String::as_str) != Some(slot)
        && m.numbered.get(&c.subject.binding).map(String::as_str) != Some(slot)
        && !(c.subject.binding <= m.args && slot == format!("(parameter {})", c.subject.binding))
    {
        return Skip("binding/slot");
    }
    if !obs.iter().all(|o| graph.valid(o)) {
        return Skip("unidentified cut/edge");
    }
    if c.template == "moved"
        && obs.iter().any(|o| {
            m.steps[&o.start.at]
                .operands
                .iter()
                .any(|(i, k, p)| *i == c.subject.binding && k == "Move" && !whole(p, *i))
        })
    {
        return Skip("source projection absent from subject");
    }
    if c.template == "last_use.path" && r.text.contains("last use of the caller's") {
        let l = c.subject.binding;
        let kind = if m.mutable.contains(&l) {
            "mutable"
        } else {
            "shared"
        };
        if l == 0
            || l > m.args
            || !m.input_refs.contains(&l)
            || !m.refs.contains(&l)
            || !r.text.contains(&format!(
                "last use of the caller's {kind} reference in this {}",
                if m.closure_body {
                    "closure"
                } else {
                    "function"
                }
            ))
        {
            return Skip("unproved caller parameter");
        }
    }
    if c.template.starts_with("last_use") && obs.iter().any(|o| o.start.phase != Phase::At) {
        return Fail("wrong read phase".into());
    }
    if c.template == "scope_end"
        && (r.text.starts_with("On the path only the borrow checker checks")
            || r.text.starts_with("On the If let path,"))
    {
        return Skip("embedded qualifier");
    }
    let condition = match words(c, slot, r) {
        Ok(s) => s,
        Err(e) => return Fail(format!("{e}: {}", r.text)),
    };
    if c.template.starts_with("last_use")
        && r.text.contains("use of this ")
        && r.text.contains("use of this reference") != m.refs.contains(&c.subject.binding)
    {
        return Fail(format!(
            "reference/value slot disagrees with rustc _{}",
            c.subject.binding
        ));
    }
    let some = c.computed.is_none() && matches!(c.template.as_str(), "last_use.one" | "last_use.some");
    let force = if some {
        "Existential"
    } else if condition.is_empty() {
        "Universal"
    } else {
        "Conditional"
    };
    if c.stated.force != force
        || c.computed.as_ref().is_some_and(|v| v.force != force)
        || r.qualifier.is_empty() != c.stated.asserted.is_empty()
    {
        return Fail(format!("wording/force mismatch {force} {:?}", c.stated));
    }
    let Some(scope) = graph.scope(&condition, some) else {
        return Skip("ambiguous or unsupported qualifier");
    };
    if c.computed.is_some()
        && (c.selected != c.support.yes
            || !c.support.unknown.is_empty()
            || !c.support.maybe.is_empty()
            || c.support.yes.is_empty())
    {
        return Fail("incomplete computed selection".into());
    }
    let mut result = Results::default();
    let mut unknown = None;
    for (i, o) in obs.iter().enumerate() {
        if let Err(why) = graph.walk(c, c.subject.binding, o, i, &scope, &mut result, false) {
            // A union can contain multiple StorageDead instructions for
            // the same local, including an unreachable guard cleanup.
            // Such a cleanup cannot contradict the scope boundary. Check
            // its exact instruction and still require a positive witness
            // at another member. Never waive an exhausted search.
            let dead_cleanup = c.template == "scope_end" && why == "no finished observation"
                && condition.is_empty() && o.start.via.is_none()
                && m.steps[&o.start.at].stmt == format!("StorageDead(_{});", c.subject.binding);
            if !dead_cleanup {
                unknown = Some(why);
            }
        }
    }
    if !scope.some {
        if let Some(reason) = result.no {
            return Fail(reason);
        }
    }
    if let Some(reason) = unknown {
        return Skip(reason);
    }
    if let Some(reason) = result.partition {
        return Fail(reason);
    }
    if let Some(proof) = result.yes {
        return Pass(proof);
    }
    if let Some(proof) = result.no {
        return Fail(format!("no positive witness; {proof}"));
    }
    Skip("empty asserted domain")
}

// Independent proof for a less ambitious explanation than "last use".
// Require a new shared loan of this exact binding and its immediate
// consumption as a tuple operand in the same basic block.
pub(super) fn packed_borrow(g:&Graph<'_>, c:&Claim, obs:&[Obs], slot:&str)->bool {
    let [o]=obs else {return false};
    let m=&g.b.mir;
    let l=c.subject.binding;
    if c.function!=m.function || !g.valid(o) || o.start.phase!=Phase::At
        || m.names.get(&l).map(String::as_str)!=Some(slot) {return false}
    let at=o.start.at;
    let borrow=&m.steps[&at];
    let Some(tmp)=operand(borrow,"Store") else{return false};
    borrow.operation=="ref" && operand(borrow,"SharedBorrow")==Some(l)
        && m.steps.get(&(at.0,at.1+1)).is_some_and(|s| s.operation=="aggregate"
           && s.stmt.contains(" = (") && s.inputs.iter().any(|v|v.local==tmp && v.path=="_" && v.mode=="move"))
}
