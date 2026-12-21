//! A reference with several reaching definitions (including a store
//! revisited around a loop). Each path must deliver the requested
//! origin at the observation. Each issue generates a fresh token:
//! other copies from a previous visit cannot prove this visit.
use super::*;

type Slot = (u32, Vec<usize>);
type Tokens = BTreeMap<Slot, u32>;

fn fields(path: &str) -> Option<Vec<usize>> {
    // Downcasts occupy their own namespace. Field 0 of Err and
    // field 0 of Ok can never stand in for one another.
    let mut fields = Vec::new();
    let mut rest = path.strip_prefix('_')?;
    while !rest.is_empty() {
        let variant = rest.starts_with('#');
        rest = rest.strip_prefix(if variant { '#' } else { '.' })?;
        let end = rest.find(['#', '.']).unwrap_or(rest.len());
        let index = rest[..end].parse::<u32>().ok()? as usize;
        fields.push(if variant { usize::MAX - index } else { index });
        rest = &rest[end..];
    }
    Some(fields)
}

fn forget(tokens: &mut Tokens, l: u32, path: &str) {
    let fields = fields(path);
    tokens.retain(|(v, p), _| {
        *v != l
            || fields
                .as_ref()
                .is_some_and(|q| !p.starts_with(q) && !q.starts_with(p))
    });
}

// Only Use and positional product or variant construction propagate
// references. No inference about opaque calls, deref coercions,
// unions, indexed places, or a value reached via a writable alias.
fn advance(
    g: &Graph<'_>,
    at: Loc,
    accepted: &BTreeMap<Loc, u32>,
    tokens: &mut Tokens,
) -> Option<()> {
    let m = &g.b.mir;
    let s = &m.steps[&at];
    tokens.retain(|_, k| {
        let b = &g.b.borrows[k];
        b.at != at && !g.b.killed.contains(&(*k, at)) && g.b.regions[&b.region].contains(&at)
    });
    if tokens.is_empty() && !accepted.contains_key(&at) {
        return Some(());
    }
    let mut add = Tokens::new();
    if let Some((dst, path, _)) = &s.dest {
        if !m.exposed.contains_key(dst) && !m.indirect.contains(&at) {
            if let Some(prefix) = fields(path) {
                if let Some(&k) = accepted.get(&at) {
                    add.insert((*dst, prefix), k);
                } else if s.operation == "ref" && path == "_" && !m.mutable.contains(dst) {
                    // Rust inserts &*tmp on some join edges. An exact
                    // shared reborrow retains the original referent.
                    if let [i] = s.inputs.as_slice() {
                        if i.mode == "shared"
                            && i.path == "_*"
                            && m.refs.contains(&i.local)
                            && !m.mutable.contains(&i.local)
                            && m.ref_types.contains_key(dst)
                            && m.ref_types.get(dst) == m.ref_types.get(&i.local)
                        {
                            if let Some(&k) = tokens.get(&(i.local, Vec::new())) {
                                add.insert((*dst, prefix), k);
                            }
                        }
                    }
                } else if s.operation == "use" || s.product || s.operation.starts_with("variant#") {
                    for arg in &s.inputs {
                        if !matches!(arg.mode.as_str(), "copy" | "move") {
                            continue;
                        }
                        let Some(source) = fields(&arg.path) else {
                            continue;
                        };
                        for ((l, from), &k) in tokens.iter() {
                            if *l != arg.local || !from.starts_with(&source) {
                                continue;
                            }
                            let mut to = prefix.clone();
                            if let Some(v) = s.operation.strip_prefix("variant#") {
                                to.push(usize::MAX - v.parse::<u32>().ok()? as usize);
                                to.push(arg.index);
                            } else if s.product {
                                to.push(arg.index);
                            }
                            to.extend_from_slice(&from[source.len()..]);
                            if to.len() > 6 {
                                return None;
                            }
                            add.insert((*dst, to), k);
                        }
                    }
                }
            }
        }
    }
    // Evaluate all inputs before killing moved fields. A write to a
    // sibling cannot change this slot. An unknown write kills the root.
    for (l, _, path) in &s.parts {
        forget(tokens, *l, path)
    }
    tokens.retain(|(l, _), _| !s.defs.contains(l) || s.parts.iter().any(|(i, _, _)| i == l));
    tokens.extend(add);
    (tokens.len() <= 32).then_some(())
}

fn candidates(g: &Graph<'_>, mutable: bool, root: &str) -> BTreeMap<Loc, u32> {
    let b = g.b;
    let m = &b.mir;
    let mut candidates = BTreeMap::new();
    for (&k, loan) in &b.borrows {
        let at = loan.at;
        let s = &m.steps[&at];
        let [arg] = s.inputs.as_slice() else { continue };
        if !b.issued.contains(&(k, at))
            || !b.regions.contains_key(&loan.region)
            || !s.direct_ref
            || s.operation != "ref"
            || m.indirect.contains(&at)
            || loan.base != Some(arg.local)
            || arg.mode != if mutable { "mut" } else { "shared" }
        {
            continue;
        }
        if arg.path == "_*"
            && m.input_refs.contains(&arg.local)
            && !m.exposed.contains_key(&arg.local)
        {
            if binding::place_name(m, arg.local, "_")
                .is_some_and(|n| root == format!("the caller's value (initially *{n})"))
            {
                candidates.insert(at, k);
            }
        } else if binding::place_name(m, arg.local, &arg.path).as_deref() == Some(root) {
            candidates.insert(at, k);
        }
    }
    candidates
}

pub(super) fn proves(
    g: &Graph<'_>,
    l: u32,
    root: &str,
    obs: &[Obs],
    issue: Option<Loc>,
) -> Option<()> {
    trace(g, l, root, obs, issue, false)
}

// The staged aggregate says it holds references, without naming their
// fields or mutability. Demand an actual field carrying each named
// lender for the entire observation. Sources are still individual
// issued loans propagated via exact field and variant indices.
pub(super) fn carries(g: &Graph<'_>, l: u32, root: &str, obs: &[Obs]) -> Option<()> {
    trace(g, l, root, obs, None, true)
}

fn trace(
    g: &Graph<'_>,
    l: u32,
    root: &str,
    obs: &[Obs],
    issue: Option<Loc>,
    aggregate: bool,
) -> Option<()> {
    let m = &g.b.mir;
    if m.exposed.contains_key(&l)
        || m.steps.len() > 2400
        || l <= m.args
        || obs.iter().any(|o| {
            o.stops.len() != 1 || o.start == o.stops[0] || o.stops[0].phase != Phase::Before
        })
    {
        return None;
    }
    let mut choices = candidates(g, m.mutable.contains(&l), root);
    if aggregate {
        choices.extend(candidates(g, true, root));
    }
    choices.retain(|at, _| issue.is_none_or(|i| i == *at));
    if choices.is_empty() {
        return None;
    }
    for o in obs {
        let mut seen = HashSet::new();
        let mut queue = VecDeque::from([(0, None, Tokens::new(), false)]);
        let mut found = false;
        while let Some((bb, via, mut tokens, mut inside)) = queue.pop_front() {
            if !seen.insert((bb, via, tokens.clone(), inside)) {
                continue;
            }
            if seen.len() > 1024 {
                return None;
            }
            let (term, succ) = g.edges.get(&bb)?;
            for (&at, step) in m.steps.range((bb, 0)..=*term) {
                let incoming = if at.1 == 0 { via } else { Some((bb, at.1 - 1)) };
                let here = |c: Cut| c.at == at && c.via.is_none_or(|p| Some(p) == incoming);
                if inside && here(o.stops[0]) {
                    found = true;
                    inside = false
                }
                if here(o.start) && o.start.phase != Phase::AfterNormal {
                    inside = true
                }
                let live = |values: &Tokens| {
                    values.iter().any(|((v, path), k)| {
                        if *v != l || aggregate == path.is_empty() {
                            return false;
                        }
                        let b = &g.b.borrows[k];
                        g.b.regions[&b.region].contains(&at) && !g.b.killed.contains(&(*k, at))
                    })
                };
                if inside && !live(&tokens) {
                    return None;
                }
                advance(g, at, &choices, &mut tokens)?;
                if here(o.start) && o.start.phase == Phase::AfterNormal {
                    inside = true
                }
                if inside && (!live(&tokens) || step.flag == "diverges") {
                    return None;
                }
            }
            for next in succ {
                queue.push_back((next.0, Some(*term), tokens.clone(), inside))
            }
        }
        if !found {
            return None;
        }
    }
    Some(())
}

// Point version of the interval monitor. At a join every incoming
// value of the holder must carry the chosen issue in this epoch.
// This is deliberately stricter than possible region membership.
pub(super) fn arrives(g: &Graph<'_>, h: u32, issue: Loc, cuts: &[Loc]) -> Option<()> {
    let m = &g.b.mir;
    if cuts.is_empty() || m.exposed.contains_key(&h) || m.steps.len() > 2400 || !m.refs.contains(&h)
    {
        return None;
    }
    let (&k, loan) = g.b.borrows.iter().find(|(_, b)| b.at == issue)?;
    let start = &m.steps[&issue];
    if !g.b.issued.contains(&(k, issue))
        || !start.direct_ref
        || start.operation != "ref"
        || m.indirect.contains(&issue)
        || !matches!(start.inputs.as_slice(),[i] if Some(i.local)==loan.base
            && (i.path=="_" || binding::place_name(m, i.local, &i.path).is_some()
                || i.path=="_*" && m.refs.contains(&i.local) && !m.exposed.contains_key(&i.local)
                    && m.bindings.get(&i.local).is_some_and(|b| !b.mutable))
            && i.mode==if m.mutable.contains(&h) {"mut"} else {"shared"})
    {
        return None;
    }
    let region = g.b.regions.get(&loan.region)?;
    let choices = BTreeMap::from([(issue, k)]);
    let mut reached = BTreeSet::new();
    let mut seen = HashSet::new();
    let mut todo = vec![(0, Tokens::new())];
    while let Some((bb, mut tokens)) = todo.pop() {
        if !seen.insert((bb, tokens.clone())) {
            continue;
        }
        if seen.len() > 1024 {
            return None;
        }
        let (term, succ) = g.edges.get(&bb)?;
        for (&at, _) in m.steps.range((bb, 0)..=*term) {
            if cuts.contains(&at) {
                if tokens.get(&(h, vec![])) != Some(&k)
                    || !region.contains(&at)
                    || g.b.killed.contains(&(k, at))
                    || at == issue
                {
                    return None;
                }
                reached.insert(at);
            }
            advance(g, at, &choices, &mut tokens)?;
        }
        for next in succ {
            todo.push((next.0, tokens.clone()));
        }
    }
    cuts.iter().all(|p| reached.contains(p)).then_some(())
}

pub(super) fn ends_in(g: &Graph<'_>, h: u32, issue: Loc, obs: &[Obs]) -> bool {
    let Some(cuts) = obs.iter().map(|o| o.start.via).collect::<Option<Vec<_>>>() else {
        return false;
    };
    arrives(g, h, issue, &cuts).is_some()
}
