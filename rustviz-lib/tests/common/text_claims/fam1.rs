//! Rustc-only loan checks. No support, selected atoms, or producer verdicts
//! enter the walk. The subject names a candidate loan, checked against
//! both the NLL dump and the independently extracted issue relation.
use super::*;

type Roots = BTreeMap<u32, BTreeSet<Loc>>;

pub(super) fn roots(b: &Body, local: u32) -> Roots {
    let mut out = Roots::new();
    loop {
        let n = out.len();
        for (&k, loan) in &b.borrows {
            let Some(base) = loan.base else { continue };
            if out.contains_key(&k) || !b.issued.contains(&(k, loan.at)) {
                continue;
            }
            if base != local && !out.values().any(|reads| reads.contains(&loan.at)) {
                continue;
            }
            let holders = b.holders(k);
            let Some(region) = b.regions.get(&loan.region) else {
                continue;
            };
            let reads = region
                .iter()
                .copied()
                .filter(|at| {
                    !b.fake_reads.contains(at)
                        && b.mir
                            .steps
                            .get(at)
                            .is_some_and(|s| s.uses.iter().any(|i| holders.contains(i)))
                })
                .collect();
            out.insert(k, reads);
        }
        if out.len() == n {
            return out;
        }
    }
}
pub(super) fn advance(b: &Body, loans: &Roots, at: Loc, st: &mut State) {
    for &k in loans.keys() {
        let loan = &b.borrows[&k];
        if at == loan.at && !st.started {
            st.pending.insert(k);
        } else if at == loan.at || !b.regions[&loan.region].contains(&at) || b.killed.contains(&(k, at)) {
            st.pending.remove(&k);
        }
    }
}

// A loan may be in a region after a merge without ever having been
// issued on this path. Keep those two facts separate.
#[derive(Clone, Default, Hash, PartialEq, Eq)]
struct Visit {
    issued: bool,
    alternate: bool,
    closed: bool,
    mutable: bool,
    sibling: bool,
    shared: BTreeSet<u32>,
    field: Option<u32>,
    replaced: bool,
    last_store: Option<Loc>,
    // Positive provenance only. Forget calls, unknown values and joins
    // within aggregates, rather than inferring a lender from a debug name.
    roots: BTreeMap<u32, u32>,
    indirect: BTreeMap<u32, u32>,
    live: bool,
    defined: bool,
    used: bool,
    outcome: Option<&'static str>,
    choices: BTreeMap<Loc, u32>,
    inputs: BTreeMap<u32, u32>,
}

pub(super) fn judge(g: &Graph<'_>, c: &Claim, obs: &[Obs], r: &surface::Record, slot: &str) -> Verdict {
    use Verdict::*;
    let b = g.b;
    let k = c.subject.loan.unwrap();
    let h = c.subject.binding;
    let Some(loan) = b.borrows.get(&k) else {
        return Skip("synthetic loan");
    };
    if c.subject.issue.as_deref().and_then(witness::loc) != Some(loan.at) || !b.issued.contains(&(k, loan.at)) {
        return Skip("unidentified issue");
    }
    let Some(base) = loan.base else {
        return Skip("no borrowed place");
    };
    if c.subject.origin.as_ref().and_then(|v| v["local"].as_u64()) != Some(base as u64) {
        return Skip("origin mismatch");
    }
    if !obs.iter().all(|o| g.valid(o)) {
        return Skip("invalid loan observation");
    }
    let Some(region) = b.regions.get(&loan.region) else {
        return Skip("no region");
    };
    // A two-arm label ending in the wildcard covers both successors.
    // Require a unique binary switch and the same named destination on
    // the other path before diagnosing an over-broad source attribution.
    let exhaustive = c.template == "borrow.origin"
        && r.qualifier.starts_with("On the ")
        && r.qualifier.ends_with(" and _ paths")
        && g.switches.len() == 1
        && g.switches.values().all(|sw| sw.cases.len() == 2 && sw.value.is_none());
    // Match the displayed condition to rustc's switch source. This
    // asserts only the pattern, not a subsequent Try/branch decision.
    let pattern = r
        .qualifier
        .strip_prefix("If ")
        .and_then(|q| q.split_once(" matches Some("))
        .map(|(_, tail)| format!("Some({tail}"));
    let scope = g.scope(&r.qualifier, false).or_else(|| {
        if exhaustive {
            return Some(Scope::default());
        }
        if let Some(src) = &pattern {
            let mut switches = g.switches.iter().filter(|(_, sw)| sw.option && &sw.source == src);
            let (&p, sw) = switches.next()?;
            if switches.next().is_some() {
                return None;
            }
            return Some(Scope {
                tests: vec![(p, sw.target(1)?)],
                ..Scope::default()
            });
        }
        // If an edge itself selects the asserted arm, other tests in
        // the function need not be disambiguated.
        let val = match r.qualifier.as_str() {
            "On the If path" => 1,
            "On the Else path" => 0,
            _ => return None,
        };
        obs.iter()
            .all(|o| {
                o.start
                    .via
                    .and_then(|at| g.switches.get(&at))
                    .is_some_and(|sw| sw.boolean && sw.target(val) == Some(o.start.at.0))
            })
            .then(Scope::default)
    });
    let Some(scope) = scope.filter(|s| !s.except) else {
        return Skip("unsupported loan qualifier");
    };
    let text = r
        .text
        .strip_prefix(&format!("{}: ", r.qualifier))
        .or_else(|| r.text.strip_prefix(&format!("{}, ", r.qualifier)))
        .unwrap_or(&r.text);
    let text = text.split(". ").next().unwrap().trim_end_matches('.');
    let text = text.split("; on the paths").next().unwrap();
    if text.contains(", if ")
        || text.contains("the borrow checker tracks")
        || text.starts_with("If ")
        || text.starts_with("On ")
        || text.starts_with("When ")
        || text.contains("on the paths")
        || text.contains("could ")
        || text.contains(" may ")
        || text.contains(" or ")
        || text.contains("can refer")
    {
        return Skip("embedded qualification");
    }
    let holder = matches!(
        c.template.as_str(),
        "borrow.held" | "borrow.stops" | "borrow.last_holder"
    );
    let borrower = b.mir.names.get(&h);
    if holder && (!text.contains(slot) || borrower.map(String::as_str) != Some(slot)) {
        return Skip("holder slot");
    }
    let lender = b.mir.names.get(&base);
    let explicit = lender.is_some_and(|name| {
        text.split("borrow of ").skip(1).any(|part| {
            part.trim_start_matches('*')
                .strip_prefix(name)
                .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with([' ', '.', ',', ':', ';']))
        })
    });
    let ok = match c.template.as_str() {
        "borrow.origin" => text.contains("borrowed by") && base == h,
        "borrow.end" => {
            explicit
                && (text.contains(" borrow ends") || text.contains(" ends") || text.contains("no longer used"))
                && !text.starts_with("Assigning ")
                || text.contains("mutable borrow it relies on ends")
                || text.starts_with("This mutable borrow ends")
        }
        "borrow.held" => text.ends_with("held this borrow"),
        "borrow.stops" => text.contains("doesn't use") || text.contains("stops using"),
        "borrow.continues" => {
            text.contains("borrow continues") || text.contains("borrow stays live") || text.contains("stays borrowed")
        }
        "borrow.last_holder" => {
            text.contains("uses this borrow for the last time")
                || text.contains("last use at L")
                || text.contains("was last used at L")
        }
        _ => false,
    };
    if !ok {
        return Skip("unsupported loan wording");
    }
    let carriers = b.holders(k);
    let carries = carriers.contains(&h);
    let dest = operand(&b.mir.steps[&loan.at], "Store");
    let recipient = if exhaustive && text.starts_with("The borrow written at ") {
        let names: Vec<_> = b
            .mir
            .names
            .iter()
            .filter_map(|(&i, name)| {
                (carriers.contains(&i) && text.contains(&format!("borrowed by {name};"))).then_some(i)
            })
            .collect();
        match names.as_slice() {
            [i] => Some(*i),
            _ => return Skip("ambiguous destination"),
        }
    } else {
        None
    };
    let field = borrower
        .and_then(|name| text.strip_prefix(&format!("{name}.")))
        .and_then(|suffix| suffix.split_once("'s ")?.0.parse::<usize>().ok());
    let named_holder = borrower.is_some_and(|name| {
        text.starts_with(&format!("{name}."))
            || text.starts_with(&format!("{name}'s"))
            || text.starts_with(&format!("The value {name} points to"))
    });
    let provenance = named_holder
        && (text.contains("this is the borrow of")
            || text.contains("mutable borrow it relies on")
            || text.contains("points to holds")
            || field.is_some());
    let arrow = r.kind == "arrow" && named_holder && explicit;
    let through_other = c.template == "borrow.continues"
        && text.contains("through another reference")
        && lender.is_some_and(|n| text.ends_with(&format!("{n} stays borrowed")));
    let alternatives: Vec<_> = carriers
        .iter()
        .filter(|&&i| i != h && b.mir.names.contains_key(&i))
        .collect();
    // A mutable address may escape into a call which exchanges the
    // holders. The incoming assignments cannot exclude that transfer.
    if through_other
        && b.mir.steps.values().any(|s| {
            s.operands
                .iter()
                .any(|(i, role, _)| role == "Borrow" && (*i == h || alternatives.contains(&i)))
        })
    {
        return Skip("mutable holder escape");
    }
    let track = recipient.is_some() || h != base && (provenance || holder || arrow || through_other);
    let dead = format!("StorageDead(_{h});");
    let implicit = text.starts_with("This mutable borrow ends")
        && b.mir.steps[&loan.at]
            .operands
            .iter()
            .any(|(_, role, _)| role == "Borrow");
    if holder && !carries {
        return Skip("unresolved holder flow");
    }
    let other: BTreeSet<_> = b
        .borrows
        .iter()
        .filter_map(|(&id, l)| (id != k && l.base == Some(base) && b.issued.contains(&(id, l.at))).then_some(l.at))
        .collect();
    let mut ambiguous = false;
    let mut proof = None;
    for o in obs {
        let start = o.start;
        if c.template != "borrow.origin" && start.via.is_none() {
            return Skip("missing release edge");
        }
        // A compiler falseEdge shim is transparent. If a later switch
        // selects the shim, a named pattern alone also covers its
        // siblings. Demand an actual subsequent carrier use there.
        let split = start.via.and_then(|from| {
            pattern.as_ref()?;
            if from.1 != 0 || !b.mir.steps[&from].stmt.starts_with("falseEdge") {
                return None;
            }
            let mut preds = g.edges.values().filter(|(_, succ)| succ.contains(&from));
            let &(term, _) = preds.next()?;
            (preds.next().is_none() && g.switches.contains_key(&term) && scope.tests.iter().all(|&(at, _)| at != term))
                .then_some((term, from))
        });
        let mut seen = HashSet::new();
        let mut todo = VecDeque::from([(
            0,
            None,
            Visit {
                defined: h <= b.mir.args,
                ..Default::default()
            },
            vec![],
        )]);
        let mut reached = false;
        while let Some((bb, via, mut v, mut path)) = todo.pop_front() {
            if !seen.insert((bb, via, v.clone())) {
                continue;
            }
            if seen.len() > 10000 {
                return Skip("loan walk budget");
            }
            path.push(bb);
            let Some((term, succ)) = g.edges.get(&bb) else {
                return Skip("no block");
            };
            for (&at, s) in b.mir.steps.range((bb, 0)..=*term) {
                let incoming = if at.1 == 0 { via } else { Some((bb, at.1 - 1)) };
                v.live &= region.contains(&at);
                if at == start.at && start.via.is_none_or(|p| incoming == Some(p)) && v.outcome.is_none() {
                    // The release is evaluated on arrival, before the next instruction.
                    let origin = if field.is_some() {
                        v.field
                            .as_ref()
                            .or_else(|| (field == Some(0)).then(|| v.roots.get(&h)).flatten())
                    } else if text.contains("points to holds") {
                        v.indirect.get(&h).and_then(|i| v.roots.get(i))
                    } else {
                        v.roots.get(&h)
                    };
                    let wrong = h != base
                        && (provenance || arrow && !v.issued && !v.alternate)
                        && origin.is_some_and(|i| *i != base && b.mir.names.contains_key(i))
                        && (explicit || text.contains("mutable borrow it relies on"))
                        && (!v.issued
                            || v.replaced
                            || text.contains("points to holds")
                            || text.contains("mutable borrow it relies on"));
                    let assigned = start.via.is_some_and(|via| {
                        let store = &b.mir.steps[&via];
                        dest.is_some()
                            && operand(store, "Move") == dest
                            && store.operands.iter().any(|(l, r, _)| *l == base && r == "Store")
                    });
                    let reason = match c.template.as_str() {
                        "borrow.origin" if loan.at != at => return Skip("origin placement"),
                        "borrow.origin" => "",
                        "borrow.end"
                            if arrow
                                && text.contains("'s mutable borrow of ")
                                && v.shared.contains(&h)
                                && origin == Some(&base) =>
                        {
                            "shared reborrow attributed as mutable"
                        }
                        "borrow.end" if wrong => "different reaching lender",
                        "borrow.stops"
                            if v.replaced
                                && v.roots
                                    .get(&h)
                                    .is_some_and(|&i| i != base && b.mir.names.contains_key(&i))
                                && text.contains("the borrow continues") =>
                        {
                            "holder retargeted before stop"
                        }
                        "borrow.end"
                            if !v.issued
                                && !v.alternate
                                && (explicit
                                    || implicit && !v.mutable
                                    || text.contains("mutable borrow it relies on")) =>
                        {
                            "issue bypassed"
                        }
                        _ if !v.issued => {
                            ambiguous = true;
                            ""
                        }
                        "borrow.end" if v.live => "loan live at successor",
                        "borrow.end"
                            if assigned && region.contains(&at) && text.starts_with("The mutable borrow of *") =>
                        {
                            "reborrow stored back within region"
                        }
                        "borrow.continues"
                            if through_other
                                && v.roots.get(&h) == Some(&base)
                                && !alternatives.is_empty()
                                && alternatives.iter().all(|i| {
                                    v.roots
                                        .get(i)
                                        .is_some_and(|&l| l != base && b.mir.names.contains_key(&l))
                                }) =>
                        {
                            "other holders carry different loans"
                        }
                        "borrow.continues" if !v.live && !v.alternate && explicit => "loan no longer live",
                        "borrow.continues" if !v.live => {
                            ambiguous = true;
                            ""
                        }
                        _ if holder && !v.defined => "holder never installed",
                        "borrow.last_holder" if !v.used => {
                            ambiguous = true;
                            ""
                        }
                        _ => "",
                    };
                    v.outcome = Some(reason);
                    if !reason.is_empty() && (wrong || v.replaced) {
                        v.last_store = v.last_store.or(start.via)
                    }
                }
                if at == loan.at {
                    v.sibling = false
                }
                if v.sibling
                    && v.live
                    && !b.fake_reads.contains(&at)
                    && v.outcome.is_none()
                    && matches!(c.template.as_str(), "borrow.end" | "borrow.last_holder")
                    && s.uses.iter().any(|i| carriers.contains(i) && (!holder || h == *i))
                {
                    v.outcome = Some("use on another matching continuation");
                    v.last_store = Some(at);
                }
                if implicit && s.operands.iter().any(|(_, role, _)| role == "Borrow") {
                    v.mutable = true
                }
                if v.outcome.is_some() && at == loan.at {
                    v.closed = true
                }
                v.alternate |= other.contains(&at);
                if at == loan.at {
                    v.live = true;
                    v.issued = true;
                    v.used = false;
                }
                if (v.live || v.issued && dest == Some(h) && region.contains(&at) && !v.closed)
                    && s.uses.contains(&h)
                    && !b.fake_reads.contains(&at)
                    && carries
                {
                    v.used = true;
                    if !v.closed
                        && v.outcome == Some("")
                        && matches!(c.template.as_str(), "borrow.last_holder" | "borrow.stops")
                    {
                        v.outcome = Some("holder used later");
                        v.last_store = Some(at);
                    }
                }
                if s.defs.contains(&h) || s.stmt == dead {
                    v.closed |= v.outcome.is_some();
                    v.defined = s.defs.contains(&h);
                    v.used = false;
                }
                if track && v.outcome.is_none() {
                    let target = recipient.unwrap_or(h);
                    let before = v.roots.get(&target).copied();
                    v.store(s, target, field);
                    if v.roots.get(&target).copied() != before || s.defs.contains(&target) {
                        v.replaced |= before.is_some() && v.issued;
                        v.last_store = Some(at);
                    }
                }
                v.live &= !b.killed.contains(&(k, at));
            }
            if (g.panic_exits.contains(term) || matches!(b.mir.steps[term].flag.as_str(), "return" | "diverges"))
                && scope.tests.iter().all(|(p, t)| v.choices.get(p) == Some(t))
                && scope.inputs.iter().all(|(l, t)| v.inputs.get(l) == Some(t))
            {
                if !v.issued && recipient.is_some_and(|i| v.roots.get(&i) == Some(&base)) {
                    v.outcome = Some("different origin on asserted arm");
                }
                if let Some(reason) = v.outcome {
                    reached = true;
                    let msg = format!(
                        "bw{k} {} {} -> {} via {path:?}",
                        fmt(loan.at),
                        b.mir.steps[&loan.at].stmt,
                        start.label()
                    );
                    if !reason.is_empty() {
                        let detail = v
                            .last_store
                            .map(|p| format!("; {} {}", fmt(p), b.mir.steps[&p].stmt))
                            .unwrap_or_default();
                        return Fail(format!("{reason}: {msg}{detail}"));
                    }
                    proof.get_or_insert(msg);
                }
            }
            for &to in succ {
                let mut next = v.clone();
                if let Some((at, from)) = split {
                    if *term == at {
                        next.sibling = to != from
                    }
                }
                if let Some(sw) = g.switches.get(term) {
                    if let Some(l) = sw.input.filter(|l| g.stable.contains(l)) {
                        let val = u32::from(sw.target(1) == Some(to.0));
                        if sw.target(0) != sw.target(1) && next.inputs.insert(l, val).is_some_and(|old| old != val) {
                            continue;
                        }
                    }
                    if scope.tests.iter().any(|(p, _)| p == term) {
                        if next.choices.insert(*term, to.0).is_some() {
                            return Skip("conditional loop visit");
                        }
                    }
                }
                todo.push_back((to.0, Some(*term), next, path.clone()));
            }
        }
        if !reached {
            return Skip("no completed asserted release");
        }
    }
    if ambiguous {
        return Skip("alternative or implicit loan");
    }
    proof.map_or(Skip("empty loan domain"), Pass)
}

impl Visit {
    fn store(&mut self, s: &Step, h: u32, field: Option<usize>) {
        if let Some(f) = field {
            if s.defs.contains(&h) {
                self.field = None;
                if operand(s, "Store") == Some(h) && s.stmt.starts_with(&format!("_{h} = (")) {
                    self.field = s
                        .operands
                        .iter()
                        .filter(|(_, r, _)| matches!(r.as_str(), "Move" | "Copy"))
                        .nth(f)
                        .and_then(|(l, _, p)| whole(p, *l).then(|| self.roots.get(l).copied()).flatten());
                }
            }
        }
        // A call through a mutable pointer can replace its referent.
        if s.operands.iter().any(|(_, r, _)| r == "Call") {
            for &(i, _, _) in &s.operands {
                if self.shared.contains(&i) {
                    continue;
                }
                if let Some(&dest) = self.indirect.get(&i) {
                    self.roots.remove(&dest);
                }
            }
        }
        // Forward a single borrow through whole-place stores, copies,
        // reborrows and single-operand aggregates. Track a store through
        // a known reference separately from replacement of the reference.
        let mut values = s
            .operands
            .iter()
            .filter(|(_, role, _)| matches!(role.as_str(), "Move" | "Copy" | "Borrow" | "SharedBorrow"));
        let source = operand(s, "Move");
        let shared = s.operands.iter().any(|(_, role, _)| role == "SharedBorrow")
            || source.is_some_and(|i| self.shared.contains(&i));
        let value = values.next().and_then(|(i, role, p)| {
            if values.next().is_some() {
                return None;
            }
            if role.ends_with("Borrow") && whole(p, *i) {
                Some((*i, true))
            } else if whole(p, *i) || p == &format!("(*_{i})") {
                self.roots.get(i).copied().map(|r| (r, false))
            } else {
                None
            }
        });
        for i in &s.defs {
            self.roots.remove(i);
            self.indirect.remove(i);
            self.shared.remove(i);
        }
        for (i, role, p) in &s.operands {
            if role != "Store" {
                continue;
            }
            if whole(p, *i) {
                if let Some((r, direct)) = value {
                    self.roots.insert(*i, r);
                    if shared {
                        self.shared.insert(*i);
                    }
                    if direct {
                        self.indirect.insert(*i, r);
                    }
                }
            } else if p == &format!("(*_{i})") {
                if let Some(&dest) = self.indirect.get(i) {
                    if dest == h && self.issued {
                        self.replaced = true
                    }
                    self.roots.remove(&dest);
                    if let Some((r, _)) = value {
                        self.roots.insert(dest, r);
                    }
                }
            } else {
                self.roots.remove(i);
            }
        }
    }
}
